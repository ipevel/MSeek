import Foundation
import NetworkExtension
import os
import MSeekManagerHeader

let appBundleIdentifier = Bundle.main.bundleIdentifier ?? ""
let tunnelBundleIdentifier = appBundleIdentifier + ".tunnel.systemextension"
let logger = Logger(subsystem: appBundleIdentifier, category: "manager")

private let configurationName = "MSeek for Mac"
private let preferencesTimeout: TimeInterval = 20

final class TunnelController {
  static let shared = TunnelController()

  private let lifecycle = DispatchSemaphore(value: 1)
  private let cacheLock = NSLock()
  private var cached: NETunnelProviderManager?

  func configure(includeAllNetworks: Bool) throws {
    let deadline = try Deadline(seconds: preferencesTimeout)
    try deadline.withLock(lifecycle, "configure the tunnel") {
      _ = try configured(includeAllNetworks: includeAllNetworks, before: deadline)
    }
  }

  func start(timeout: TimeInterval, includeAllNetworks: Bool) throws {
    let deadline = try Deadline(seconds: timeout)
    try deadline.withLock(lifecycle, "start the tunnel") {
      var connection = try configured(includeAllNetworks: includeAllNetworks, before: deadline).connection
      if connection.status == .disconnecting {
        try waitUntilDown(connection, StatusChanges(connection), before: deadline)
        connection = try configured(includeAllNetworks: includeAllNetworks, before: deadline).connection
      }
      if connection.status == .connected { return }
      let changes = StatusChanges(connection)
      do {
        if [.disconnected, .invalid].contains(connection.status) {
          try deadline.check("start the tunnel")
          logger.info("starting the tunnel")
          try connection.startVPNTunnel()
        }
        while connection.status != .connected {
          if changes.seen && [.disconnected, .invalid].contains(connection.status) {
            throw ManagerError.failed(try disconnectReason(connection, before: deadline))
          }
          try deadline.check("connect the tunnel")
          changes.next(before: min(deadline.end, .now() + 0.25))
        }
      } catch {
        if ![.disconnected, .invalid].contains(connection.status) { connection.stopVPNTunnel() }
        throw error
      }
    }
  }

  func stop(timeout: TimeInterval) throws {
    let deadline = try Deadline(seconds: timeout)
    try deadline.withLock(lifecycle, "stop the tunnel") {
      guard let connection = try current(before: deadline)?.connection else { return }
      let changes = StatusChanges(connection)
      if ![.disconnected, .disconnecting, .invalid].contains(connection.status) {
        try deadline.check("stop the tunnel")
        logger.info("stopping the tunnel")
        connection.stopVPNTunnel()
      }
      try waitUntilDown(connection, changes, before: deadline)
    }
  }

  func deactivate(timeout: TimeInterval) throws {
    let deadline = try Deadline(seconds: timeout)
    try deadline.withLock(lifecycle, "deactivate the system extension") {
      for manager in try loadOwned(before: deadline) {
        let connection = manager.connection
        let changes = StatusChanges(connection)
        if ![.disconnected, .disconnecting, .invalid].contains(connection.status) {
          try deadline.check("disconnect before deactivation")
          connection.stopVPNTunnel()
        }
        try waitUntilDown(connection, changes, before: deadline)
      }
      try SystemExtensionRequests.shared.deactivate(timeout: deadline.remaining("deactivate the extension"))
      cacheLock.withLock { cached = nil }
      for manager in try loadOwned(before: deadline) {
        try deadline.wait("remove the MSeek VPN configuration") { done in
          manager.removeFromPreferences { done($0.map { .failure($0) } ?? .success(())) }
        }
      }
    }
  }

  func status() throws -> Int {
    let deadline = try Deadline(seconds: preferencesTimeout)
    guard let manager = try current(before: deadline) else { return MSEEK_TUNNEL_NOT_CONFIGURED }
    switch manager.connection.status {
    case .invalid: return MSEEK_TUNNEL_INVALID
    case .disconnected: return MSEEK_TUNNEL_DISCONNECTED
    case .connecting: return MSEEK_TUNNEL_CONNECTING
    case .connected: return MSEEK_TUNNEL_CONNECTED
    case .reasserting: return MSEEK_TUNNEL_REASSERTING
    case .disconnecting: return MSEEK_TUNNEL_DISCONNECTING
    @unknown default: return MSEEK_TUNNEL_INVALID
    }
  }

  func send(_ message: Data, timeout: TimeInterval) throws -> Data {
    let deadline = try Deadline(seconds: timeout)
    guard let manager = try current(before: deadline) else { throw ManagerError.notConfigured }
    guard [.connected, .reasserting].contains(manager.connection.status),
      let session = manager.connection as? NETunnelProviderSession
    else { throw ManagerError.notConnected }
    let reply: Data? = try deadline.wait("reach the extension") { done in
      do {
        try session.sendProviderMessage(message) { done(.success($0)) }
      } catch {
        done(.failure(error))
      }
    }
    guard let reply else { throw ManagerError.failed("The MSeek extension did not answer") }
    return reply
  }

  private func configured(includeAllNetworks: Bool, before deadline: Deadline) throws -> NETunnelProviderManager {
    let manager = try load(before: deadline) ?? NETunnelProviderManager()
    let current = manager.protocolConfiguration as? NETunnelProviderProtocol
    let down = [.disconnected, .invalid].contains(manager.connection.status)
    if manager.isEnabled, manager.localizedDescription == configurationName,
      current?.providerBundleIdentifier == tunnelBundleIdentifier,
      current?.includeAllNetworks == includeAllNetworks || !down
    {
      return manager
    }
    let tunnelProtocol = NETunnelProviderProtocol()
    tunnelProtocol.providerBundleIdentifier = tunnelBundleIdentifier
    tunnelProtocol.serverAddress = configurationName
    tunnelProtocol.includeAllNetworks = includeAllNetworks
    tunnelProtocol.excludeLocalNetworks = includeAllNetworks
    manager.protocolConfiguration = tunnelProtocol
    manager.localizedDescription = configurationName
    manager.isEnabled = true
    logger.info("saving the VPN configuration, includeAllNetworks \(includeAllNetworks)")
    try deadline.wait("save the VPN configuration") { done in
      manager.saveToPreferences { done($0.map { .failure($0) } ?? .success(())) }
    }
    try deadline.wait("reload the VPN configuration") { done in
      manager.loadFromPreferences { done($0.map { .failure($0) } ?? .success(())) }
    }
    cacheLock.withLock { cached = manager }
    return manager
  }

  private func current(before deadline: Deadline) throws -> NETunnelProviderManager? {
    try deadline.check("read the VPN configuration")
    if let manager = cacheLock.withLock({ cached }), manager.connection.status != .invalid {
      return manager
    }
    return try load(before: deadline)
  }

  private func load(before deadline: Deadline) throws -> NETunnelProviderManager? {
    let manager = try loadOwned(before: deadline).first
    cacheLock.withLock { cached = manager }
    return manager
  }

  private func loadOwned(before deadline: Deadline) throws -> [NETunnelProviderManager] {
    let managers: [NETunnelProviderManager] = try deadline.wait(
      "load the VPN configuration"
    ) { done in
      NETunnelProviderManager.loadAllFromPreferences { managers, error in
        done(error.map { .failure($0) } ?? .success(managers ?? []))
      }
    }
    return managers.filter {
      ($0.protocolConfiguration as? NETunnelProviderProtocol)?.providerBundleIdentifier
        == tunnelBundleIdentifier
    }
  }

  private func waitUntilDown(
    _ connection: NEVPNConnection, _ changes: StatusChanges, before deadline: Deadline
  ) throws {
    while ![.disconnected, .invalid].contains(connection.status) {
      try deadline.check("stop the tunnel")
      changes.next(before: min(deadline.end, .now() + 0.25))
    }
  }

  private func disconnectReason(_ connection: NEVPNConnection, before deadline: Deadline) throws -> String {
    let error: Error? = try deadline.wait("read why the tunnel stopped") { done in
      connection.fetchLastDisconnectError { done(.success($0)) }
    }
    guard let error else { return "The MSeek tunnel stopped while connecting" }
    return "The MSeek tunnel stopped while connecting: \(error.localizedDescription)"
  }
}

private final class StatusChanges {
  private let lock = NSLock()
  private let changed = DispatchSemaphore(value: 0)
  private var count = 0
  private var observer: NSObjectProtocol?

  init(_ connection: NEVPNConnection) {
    observer = NotificationCenter.default.addObserver(
      forName: .NEVPNStatusDidChange, object: connection, queue: nil
    ) { [weak self] _ in
      guard let self else { return }
      self.lock.withLock {
        self.count += 1
        self.changed.signal()
      }
    }
  }

  deinit {
    if let observer { NotificationCenter.default.removeObserver(observer) }
  }

  var seen: Bool { lock.withLock { count > 0 } }

  func next(before limit: DispatchTime) {
    _ = changed.wait(timeout: limit)
  }
}
