import Foundation
import HealthKit

/// Reads HealthKit incrementally (anchored queries) and wakes on changes (observer queries
/// + background delivery). Everything after reading goes to the Rust engine.
final class HealthReader {
    let store = HKHealthStore()

    func requestAuthorization() async throws {
        try await store.requestAuthorization(toShare: [], read: HealthTypes.readTypes)
        try await MindAndMeds.requestMedicationAccess(store)
    }

    /// Must run in `application(_:didFinishLaunchingWithOptions:)` so the handlers exist
    /// before HealthKit delivers updates.
    func startObserving(onChange: @escaping (HKSampleType, @escaping () -> Void) -> Void) {
        for type in HealthTypes.sampleTypes {
            let q = HKObserverQuery(sampleType: type, predicate: nil) { _, completion, error in
                guard error == nil else { completion(); return }
                // Completion must always be called, otherwise HealthKit backs off and
                // stops after three misses.
                onChange(type, completion)
            }
            store.execute(q)
            store.enableBackgroundDelivery(for: type, frequency: .immediate) { _, _ in }
        }
    }

    /// Fetches everything since the stored anchor and hands it to the engine together
    /// with the new anchor (one transaction on the Rust side).
    func pull(_ type: HKSampleType, into engine: ExportEngine, limit: Int = 5_000) async throws -> UInt64 {
        let kind = HealthTypes.kind(type)
        if kind == "medicationDoseEvent" { await MindAndMeds.refreshMedicationNames(store) }
        var total: UInt64 = 0
        while true {
            let anchor = try engine.anchor(kind: kind).flatMap {
                try NSKeyedUnarchiver.unarchivedObject(ofClass: HKQueryAnchor.self, from: $0)
            }
            let (added, deleted, newAnchor) = try await anchored(type, anchor: anchor, limit: limit)
            let anchorData = try newAnchor.map {
                try NSKeyedArchiver.archivedData(withRootObject: $0, requiringSecureCoding: true)
            }
            total += try engine.ingestHealth(
                kind: kind,
                samples: added.compactMap(Self.convert),
                deleted: deleted.map { Deletion(uuid: $0.uuid.uuidString, kind: kind) },
                newAnchor: anchorData)
            if added.count + deleted.count < limit { return total }
        }
    }

    private func anchored(_ type: HKSampleType, anchor: HKQueryAnchor?, limit: Int)
        async throws -> ([HKSample], [HKDeletedObject], HKQueryAnchor?)
    {
        try await withCheckedThrowingContinuation { cont in
            let q = HKAnchoredObjectQuery(type: type, predicate: nil, anchor: anchor, limit: limit) {
                _, added, deleted, newAnchor, error in
                if let error { cont.resume(throwing: error) } else {
                    cont.resume(returning: (added ?? [], deleted ?? [], newAnchor))
                }
            }
            store.execute(q)
        }
    }

    /// Range query for manual file export (does not touch anchors).
    func samples(_ type: HKSampleType, from: Date, to: Date) async throws -> [Sample] {
        try await withCheckedThrowingContinuation { cont in
            let pred = HKQuery.predicateForSamples(withStart: from, end: to)
            let q = HKSampleQuery(sampleType: type, predicate: pred, limit: HKObjectQueryNoLimit,
                                  sortDescriptors: nil) { _, s, error in
                if let error { cont.resume(throwing: error) } else {
                    cont.resume(returning: (s ?? []).compactMap(Self.convert))
                }
            }
            store.execute(q)
        }
    }

    static func convert(_ s: HKSample) -> Sample? {
        var value: Double?
        var unit: String?
        var category: Int64?
        var meta: [MetaEntry] = (s.metadata ?? [:]).compactMap { k, v -> MetaEntry? in
            switch v {
            case let v as String: MetaEntry(key: k, value: v)
            case let v as NSNumber: MetaEntry(key: k, value: v.stringValue)
            case let v as Date: MetaEntry(key: k, value: ISO8601DateFormatter().string(from: v))
            default: nil
            }
        }
        if let extra = MindAndMeds.convert(s) {
            value = extra.value
            unit = extra.unit
            meta += extra.meta
        } else {
        switch s {
        case let q as HKQuantitySample:
            guard let u = HealthTypes.unit(for: q.quantityType) else { return nil }
            value = q.quantity.doubleValue(for: u)
            unit = u.unitString
        case let c as HKCategorySample:
            category = Int64(c.value)
        case let w as HKWorkout:
            value = w.duration
            unit = "s"
            meta.append(MetaEntry(key: "activityType", value: String(w.workoutActivityType.rawValue)))
            if let kcal = w.statistics(for: HKQuantityType(.activeEnergyBurned))?.sumQuantity() {
                meta.append(MetaEntry(key: "activeEnergyKcal", value: String(kcal.doubleValue(for: .kilocalorie()))))
            }
        default:
            return nil
        }
        }
        return Sample(
            uuid: s.uuid.uuidString,
            kind: HealthTypes.kind(s.sampleType),
            startMs: Int64(s.startDate.timeIntervalSince1970 * 1000),
            endMs: Int64(s.endDate.timeIntervalSince1970 * 1000),
            value: value, unit: unit, category: category,
            source: s.sourceRevision.source.name,
            device: s.device?.name ?? s.device?.model,
            metadata: meta)
    }
}
