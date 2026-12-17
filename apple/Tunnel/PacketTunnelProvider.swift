import Foundation
import NetworkExtension
import os

final class PacketTunnelProvider: NEPacketTunnelProvider {
  private let messages = DispatchQueue(
    label: tunnelIdentifier + ".messages", attributes: .concurrent)
  private let lifecycle = DispatchQueue(label: tunnelIdentifier + ".lifecycle")
  private var stopping = false

  override init() {
    super.init()
    do { Core.crashLogs(home: try Self.coreHome()) }
    catch { logger.error("crash directory unavailable: \(error.localizedDescription, privacy: .public)") }
  }

  override func startTunnel(
    options: [String: NSObject]?, completionHandler: @escaping (Error?) -> Void
  ) {
    let network: TunnelNetwork
    do {
      network = try Core.network()
    } catch {
      completionHandler(error)
      return
    }
    setTunnelNetworkSettings(network.settings()) { error in
      self.lifecycle.async {
        completionHandler(self.attach(after: error))
      }
    }
  }

  private func attach(after settingsError: Error?) -> Error? {
    if let settingsError {
      logger.error("network settings failed: \(settingsError.localizedDescription, privacy: .public)")
      return settingsError
    }
    guard !stopping else { return TunnelError("The tunnel stopped while it was starting") }
    guard let tunnel = TunnelDescriptor.find() else {
      return TunnelError("Could not find the tunnel's utun descriptor")
    }
    let includeAllNetworks = protocolConfiguration.includeAllNetworks
    do {
      try Core.attach(
        tunnel.fileDescriptor, home: try Self.coreHome(),
        includeAllNetworks: includeAllNetworks)
    } catch {
      logger.error("attaching the core failed: \(error.localizedDescription, privacy: .public)")
      return error
    }
    logger.info(
      "core attached to \(tunnel.interfaceName, privacy: .public), fd \(tunnel.fileDescriptor), includeAllNetworks \(includeAllNetworks)"
    )
    return nil
  }

  override func stopTunnel(
    with reason: NEProviderStopReason, completionHandler: @escaping () -> Void
  ) {
    logger.info("stopping, reason \(reason.rawValue)")
    lifecycle.async {
      self.stopping = true
      Core.detach()
      completionHandler()
    }
  }

  override func handleAppMessage(_ messageData: Data, completionHandler: ((Data?) -> Void)?) {
    messages.async {
      completionHandler?(Core.handle(messageData))
    }
  }

  private static func coreHome() throws -> URL {
    try FileManager.default.url(
      for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true
    ).appendingPathComponent(tunnelIdentifier + "/core", isDirectory: true)
  }
}

struct TunnelError: LocalizedError {
  let errorDescription: String?

  init(_ description: String) { errorDescription = description }
}

let tunnelIdentifier = Bundle.main.bundleIdentifier ?? ""
let logger = Logger(subsystem: String(tunnelIdentifier.dropLast(".tunnel.systemextension".count)), category: "tunnel")
