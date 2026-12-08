import Foundation

/// Executes requests built by the Rust engine. Pins the server certificate (SHA-256 of the
/// leaf's DER bytes) when the request carries a fingerprint.
final class Transport: NSObject, URLSessionDelegate {
    private lazy var session: URLSession = {
        let cfg = URLSessionConfiguration.default
        cfg.waitsForConnectivity = false
        cfg.timeoutIntervalForRequest = 30
        return URLSession(configuration: cfg, delegate: self, delegateQueue: nil)
    }()
    private var pins: [String: String] = [:]  // host -> sha256
    private let lock = NSLock()

    /// Returns the HTTP status, 0 on network error.
    func send(_ r: HttpRequest) async -> UInt16 {
        guard let url = URL(string: r.url) else { return 0 }
        if let pin = r.pinnedCertSha256, let host = url.host {
            lock.withLock { pins[host] = pin }
        }
        var req = URLRequest(url: url)
        req.httpMethod = r.method
        req.httpBody = r.body
        for h in r.headers { req.setValue(h.value, forHTTPHeaderField: h.name) }
        do {
            let (_, resp) = try await session.data(for: req)
            return UInt16((resp as? HTTPURLResponse)?.statusCode ?? 0)
        } catch {
            return 0
        }
    }

    func urlSession(_ session: URLSession, didReceive challenge: URLAuthenticationChallenge)
        async -> (URLSession.AuthChallengeDisposition, URLCredential?)
    {
        let space = challenge.protectionSpace
        guard space.authenticationMethod == NSURLAuthenticationMethodServerTrust,
              let trust = space.serverTrust else { return (.performDefaultHandling, nil) }
        guard let pin = lock.withLock({ pins[space.host] }) else { return (.performDefaultHandling, nil) }
        guard let chain = SecTrustCopyCertificateChain(trust) as? [SecCertificate], let leaf = chain.first
        else { return (.cancelAuthenticationChallenge, nil) }
        let der = SecCertificateCopyData(leaf) as Data
        // Self-signed dashboard cert: trust it exactly when the fingerprint matches.
        return hexSha256(data: der) == pin
            ? (.useCredential, URLCredential(trust: trust))
            : (.cancelAuthenticationChallenge, nil)
    }
}
