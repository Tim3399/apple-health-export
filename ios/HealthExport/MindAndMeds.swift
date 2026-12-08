import HealthKit

/// State of Mind (iOS 18) and Medications (iOS 26). Wire format agreed with the life
/// dashboard:
/// - `stateOfMind`: value = valence (-1...1), meta.labels = comma-separated label names,
///   meta.kind = momentaryEmotion | dailyMood.
/// - `medicationDoseEvent`: value = dose quantity, meta.medication = name,
///   meta.status = taken | skipped | snoozed | notInteracted | notLogged | notificationNotSent.
///   Only `taken` counts as an intake; the dashboard filters on it.
enum MindAndMeds {
    static var sampleTypes: [HKSampleType] {
        var t: [HKSampleType] = []
        if #available(iOS 18, *) { t.append(HKObjectType.stateOfMindType()) }
        if #available(iOS 26, *) { t.append(HKObjectType.medicationDoseEventType()) }
        return t
    }

    /// Types for the normal read request. Dose events are excluded: they are granted per
    /// medication via per-object authorization (WWDC25 session 321).
    static var readTypes: [HKSampleType] {
        if #available(iOS 18, *) { return [HKObjectType.stateOfMindType()] }
        return []
    }

    static func kind(_ type: HKSampleType) -> String? {
        if #available(iOS 18, *), type == HKObjectType.stateOfMindType() { return "stateOfMind" }
        if #available(iOS 26, *), type == HKObjectType.medicationDoseEventType() { return "medicationDoseEvent" }
        return nil
    }

    /// Asks the user which medications to share. Untested [needs device with iOS 26].
    static func requestMedicationAccess(_ store: HKHealthStore) async throws {
        if #available(iOS 26, *) {
            try await store.requestPerObjectReadAuthorization(
                for: HKObjectType.userAnnotatedMedicationType(), predicate: nil)
        }
    }

    /// concept identifier -> nickname or display name. Refreshed before each pull.
    nonisolated(unsafe) private static var names: [AnyHashable: String] = [:]

    static func refreshMedicationNames(_ store: HKHealthStore) async {
        if #available(iOS 26, *) {
            guard let meds = try? await HKUserAnnotatedMedicationQueryDescriptor().result(for: store) else { return }
            var n: [AnyHashable: String] = [:]
            for m in meds { n[AnyHashable(m.medication.identifier)] = m.nickname ?? m.medication.displayText }
            names = n
        }
    }

    /// Converts the two new sample classes; `nil` for anything else.
    static func convert(_ s: HKSample) -> (value: Double?, unit: String?, meta: [MetaEntry])? {
        if #available(iOS 18, *), let m = s as? HKStateOfMind {
            return (m.valence, nil, [
                MetaEntry(key: "labels", value: m.labels.map(labelName).joined(separator: ",")),
                MetaEntry(key: "kind", value: m.kind == .dailyMood ? "dailyMood" : "momentaryEmotion"),
            ])
        }
        if #available(iOS 26, *), let d = s as? HKMedicationDoseEvent {
            var meta = [
                MetaEntry(key: "medication", value: names[AnyHashable(d.medicationConceptIdentifier)] ?? "Unbekannt"),
                MetaEntry(key: "status", value: statusName(d.logStatus)),
            ]
            if let sched = d.scheduledDate {
                meta.append(MetaEntry(key: "scheduled", value: ISO8601DateFormatter().string(from: sched)))
            }
            return (d.doseQuantity, d.unit.unitString, meta)
        }
        return nil
    }

    @available(iOS 26, *)
    static func statusName(_ s: HKMedicationDoseEvent.LogStatus) -> String {
        switch s {
        case .taken: "taken"
        case .skipped: "skipped"
        case .snoozed: "snoozed"
        case .notInteracted: "notInteracted"
        case .notLogged: "notLogged"
        case .notificationNotSent: "notificationNotSent"
        @unknown default: "unknown"
        }
    }

    @available(iOS 18, *)
    static func labelName(_ l: HKStateOfMind.Label) -> String {
        switch l {
        case .amazed: "amazed"
        case .amused: "amused"
        case .angry: "angry"
        case .annoyed: "annoyed"
        case .anxious: "anxious"
        case .ashamed: "ashamed"
        case .brave: "brave"
        case .calm: "calm"
        case .confident: "confident"
        case .content: "content"
        case .disappointed: "disappointed"
        case .discouraged: "discouraged"
        case .disgusted: "disgusted"
        case .drained: "drained"
        case .embarrassed: "embarrassed"
        case .excited: "excited"
        case .frustrated: "frustrated"
        case .grateful: "grateful"
        case .guilty: "guilty"
        case .happy: "happy"
        case .hopeful: "hopeful"
        case .hopeless: "hopeless"
        case .indifferent: "indifferent"
        case .irritated: "irritated"
        case .jealous: "jealous"
        case .joyful: "joyful"
        case .lonely: "lonely"
        case .overwhelmed: "overwhelmed"
        case .passionate: "passionate"
        case .peaceful: "peaceful"
        case .proud: "proud"
        case .relieved: "relieved"
        case .sad: "sad"
        case .satisfied: "satisfied"
        case .scared: "scared"
        case .stressed: "stressed"
        case .surprised: "surprised"
        case .worried: "worried"
        @unknown default: "unknown"
        }
    }
}
