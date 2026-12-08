import EventKit

/// Snapshot of all reminders (EventKit has no change anchors).
final class RemindersReader {
    private let store = EKEventStore()

    func requestAccess() async throws -> Bool {
        try await store.requestFullAccessToReminders()
    }

    func all() async -> [Reminder] {
        await withCheckedContinuation { cont in
            let pred = store.predicateForReminders(in: nil)
            store.fetchReminders(matching: pred) { items in
                let out = (items ?? []).map { r in
                    Reminder(
                        id: r.calendarItemIdentifier,
                        title: r.title ?? "",
                        list: r.calendar?.title ?? "",
                        dueMs: r.dueDateComponents?.date.map { Int64($0.timeIntervalSince1970 * 1000) },
                        completed: r.isCompleted,
                        completedMs: r.completionDate.map { Int64($0.timeIntervalSince1970 * 1000) },
                        priority: Int64(r.priority),
                        notes: r.notes)
                }
                cont.resume(returning: out)
            }
        }
    }
}
