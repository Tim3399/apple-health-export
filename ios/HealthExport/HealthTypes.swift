import HealthKit

/// Exported HealthKit types and the unit each quantity is reported in.
/// Correlation types (blood pressure) are not supported by background delivery, so their
/// parts (systolic/diastolic) are listed individually.
enum HealthTypes {
    static let quantities: [(HKQuantityTypeIdentifier, HKUnit)] = [
        (.bodyMass, .gramUnit(with: .kilo)),
        (.bodyFatPercentage, .percent()),
        (.stepCount, .count()),
        (.heartRate, HKUnit.count().unitDivided(by: .minute())),
        (.restingHeartRate, HKUnit.count().unitDivided(by: .minute())),
        (.heartRateVariabilitySDNN, .secondUnit(with: .milli)),
        (.activeEnergyBurned, .kilocalorie()),
        (.bloodPressureSystolic, .millimeterOfMercury()),
        (.bloodPressureDiastolic, .millimeterOfMercury()),
    ]
    static let categories: [HKCategoryTypeIdentifier] = [.sleepAnalysis]

    static var sampleTypes: [HKSampleType] {
        quantities.map { HKQuantityType($0.0) } + categories.map { HKCategoryType($0) } + [HKWorkoutType.workoutType()]
            + MindAndMeds.sampleTypes
    }

    /// Types for `requestAuthorization(read:)`; dose events use per-object authorization.
    static var readTypes: Set<HKObjectType> {
        Set(quantities.map { HKQuantityType($0.0) } + categories.map { HKCategoryType($0) }
            + [HKWorkoutType.workoutType()] + MindAndMeds.readTypes)
    }

    static func unit(for type: HKQuantityType) -> HKUnit? {
        quantities.first { HKQuantityType($0.0) == type }?.1
    }

    /// Short name used on the wire, e.g. `stepCount`.
    static func kind(_ type: HKSampleType) -> String {
        if type == HKWorkoutType.workoutType() { return "workout" }
        if let k = MindAndMeds.kind(type) { return k }
        return type.identifier
            .replacingOccurrences(of: "HKQuantityTypeIdentifier", with: "")
            .replacingOccurrences(of: "HKCategoryTypeIdentifier", with: "")
            .lowercasedFirst()
    }
}

private extension String {
    func lowercasedFirst() -> String { prefix(1).lowercased() + dropFirst() }
}
