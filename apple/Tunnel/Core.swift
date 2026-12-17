import Foundation
import MSeekCore

enum Core {
  static func crashLogs(home: URL) {
    home.path.withCString { mseek_crash_logs(UnsafeMutablePointer(mutating: $0)) }
  }

  static func network() throws -> TunnelNetwork {
    var length = 0
    guard let buffer = mseek_tunnel_network(&length) else {
      throw TunnelError("The core did not describe the tunnel's network")
    }
    defer { mseek_free(buffer) }
    let decoder = JSONDecoder()
    decoder.keyDecodingStrategy = .convertFromSnakeCase
    return try decoder.decode(TunnelNetwork.self, from: Data(bytes: buffer, count: length))
  }

  static func attach(
    _ fileDescriptor: Int32, home: URL, includeAllNetworks: Bool
  ) throws {
    let failure = home.path.withCString { home in
      mseek_attach_tun(fileDescriptor, UnsafeMutablePointer(mutating: home), nil, includeAllNetworks)
    }
    if let failure {
      defer { mseek_free(failure) }
      throw TunnelError(String(cString: failure))
    }
  }

  static func detach() {
    mseek_detach_tun()
  }

  static func handle(_ request: Data) -> Data? {
    request.withUnsafeBytes { bytes in
      var length = 0
      guard
        let response = mseek_handle_message(
          UnsafeMutableRawPointer(mutating: bytes.baseAddress), bytes.count, &length)
      else { return nil }
      defer { mseek_free(response) }
      return Data(bytes: response, count: length)
    }
  }
}
