import Foundation
import HealthKit

/// Glue: HealthKit/EventKit -> Rust engine -> URLSession.
@MainActor
final class SyncCoordinator: ObservableObject {
    static let shared = SyncCoordinator()
    static let dashboardId = "dashboard"

    let health = HealthReader()
    let reminders = RemindersReader()
    private let transport = Transport()
    let engine: ExportEngine

    @Published var pending: UInt64 = 0
    @Published var lastStatus = "–"
    @Published var dashboardName: String? = UserDefaults.standard.string(forKey: "dashboard.name")

    private init() {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true,
            attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication])
        let deviceId = UserDefaults.standard.string(forKey: "device.id") ?? {
            let id = UUID().uuidString
            UserDefaults.standard.set(id, forKey: "device.id")
            return id
        }()
        engine = try! ExportEngine(dbPath: dir.appendingPathComponent("outbox.sqlite").path, deviceId: deviceId)
    }

    var dashboard: TargetConfig? {
        guard let url = UserDefaults.standard.string(forKey: "dashboard.url") else { return nil }
        return TargetConfig(id: Self.dashboardId, kind: .dashboard, url: url,
                            certSha256: UserDefaults.standard.string(forKey: "dashboard.fp"))
    }

    func pair(code: String) throws {
        let p = try parsePairing(payload: code)
        UserDefaults.standard.set(p.url, forKey: "dashboard.url")
        UserDefaults.standard.set(p.certSha256, forKey: "dashboard.fp")
        UserDefaults.standard.set(p.name, forKey: "dashboard.name")
        Keychain.set(p.token, for: "dashboard.token")
        try engine.addTarget(id: Self.dashboardId)
        dashboardName = p.name
    }

    func unpair() throws {
        try engine.removeTarget(id: Self.dashboardId)
        Keychain.delete("dashboard.token")
        ["dashboard.url", "dashboard.fp", "dashboard.name"].forEach(UserDefaults.standard.removeObject)
        dashboardName = nil
    }

    func startObserving() {
        health.startObserving { type, done in
            Task { @MainActor in
                _ = try? await self.health.pull(type, into: self.engine)
                await self.flush()
                done()
            }
        }
    }

    /// Full run: all types + reminders, then send.
    func syncAll() async {
        for t in HealthTypes.sampleTypes { _ = try? await health.pull(t, into: engine) }
        if (try? await reminders.requestAccess()) == true {
            _ = try? engine.ingestReminders(reminders: await reminders.all())
        }
        await flush()
    }

    func flush() async {
        guard let target = dashboard else { return }
        let secret = Keychain.get("dashboard.token")
        for _ in 0..<50 {
            let now = Int64(Date().timeIntervalSince1970 * 1000)
            guard let plan = try? engine.nextRequest(target: target, maxChanges: 500, nowMs: now, secret: secret)
            else { break }
            switch plan {
            case .idle: lastStatus = "Aktuell"; break
            case .waitUntil(let ms): lastStatus = "Retry \(Date(timeIntervalSince1970: Double(ms) / 1000).formatted(date: .omitted, time: .shortened))"
            case .send(let batchId, let request):
                let status = await transport.send(request)
                let outcome = try? engine.report(targetId: target.id, batchId: batchId, status: status,
                                                 nowMs: Int64(Date().timeIntervalSince1970 * 1000))
                lastStatus = "\(status) \(outcome.map { "\($0)" } ?? "")"
                if outcome == .delivered { continue }
            }
            break
        }
        pending = (try? engine.pendingCount(targetId: target.id)) ?? 0
    }
}
