import SwiftUI
import UniformTypeIdentifiers

struct ContentView: View {
    @EnvironmentObject var sync: SyncCoordinator
    @State private var code = ""
    @State private var error: String?
    @State private var exportURL: URL?
    @State private var days = 30
    @State private var scanning = false

    var body: some View {
        NavigationStack {
            Form {
                Section("Dashboard") {
                    if let name = sync.dashboardName {
                        LabeledContent("Gekoppelt", value: name)
                        LabeledContent("Ausstehend", value: "\(sync.pending)")
                        LabeledContent("Status", value: sync.lastStatus)
                        Button("Jetzt synchronisieren") { Task { await sync.syncAll() } }
                        Button("Entkoppeln", role: .destructive) { try? sync.unpair() }
                    } else {
                        if QRScanner.isAvailable {
                            Button("QR-Code scannen") { scanning = true }
                        }
                        TextField("Kopplungscode (ahexport://pair?…)", text: $code, axis: .vertical)
                            .textInputAutocapitalization(.never).autocorrectionDisabled()
                        Button("Koppeln") {
                            do { try sync.pair(code: code); code = "" } catch { self.error = "\(error)" }
                        }
                    }
                }
                Section("Datei-Export") {
                    Stepper("Letzte \(days) Tage", value: $days, in: 1...3650)
                    Button("CSV erstellen") { Task { await export(csv: true) } }
                    Button("NDJSON erstellen") { Task { await export(csv: false) } }
                    if let exportURL { ShareLink(item: exportURL) }
                }
                Section {
                    Button("Health-Zugriff erlauben") {
                        Task {
                            do { try await sync.health.requestAuthorization() } catch { self.error = "\(error)" }
                        }
                    }
                }
                if let error { Section("Fehler") { Text(error).foregroundStyle(.red) } }
            }
            .navigationTitle("Health Export")
            .sheet(isPresented: $scanning) {
                QRScanner { code in
                    scanning = false
                    do { try sync.pair(code: code) } catch { self.error = "\(error)" }
                }
                .ignoresSafeArea()
            }
        }
    }

    private func export(csv: Bool) async {
        let to = Date(), from = Calendar.current.date(byAdding: .day, value: -days, to: to)!
        var all: [Sample] = []
        for t in HealthTypes.sampleTypes {
            all += (try? await sync.health.samples(t, from: from, to: to)) ?? []
        }
        let text = csv ? encodeCsv(samples: all) : encodeNdjson(samples: all)
        let url = FileManager.default.temporaryDirectory
            .appendingPathComponent("health-export-\(Int(to.timeIntervalSince1970)).\(csv ? "csv" : "ndjson")")
        do {
            try text.write(to: url, atomically: true, encoding: .utf8)
            exportURL = url
        } catch { self.error = "\(error)" }
    }
}
