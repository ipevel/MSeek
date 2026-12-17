import MSeekManagerHeader

struct ManagerError: Error {
  let result: Int
  let message: String

  static func failed(_ message: String) -> ManagerError {
    ManagerError(result: MSEEK_MANAGER_FAILED, message: message)
  }

  static func timedOut(_ message: String) -> ManagerError {
    ManagerError(result: MSEEK_MANAGER_TIMED_OUT, message: message)
  }

  static let notConfigured = ManagerError(
    result: MSEEK_MANAGER_NOT_CONFIGURED, message: "MSeek has no VPN configuration yet")

  static let notConnected = ManagerError(
    result: MSEEK_MANAGER_NOT_CONNECTED, message: "The MSeek tunnel is not connected")

  static let needsApproval = ManagerError(
    result: MSEEK_MANAGER_NEEDS_APPROVAL,
    message: "Allow the MSeek network extension in System Settings")

  static let needsReboot = ManagerError(
    result: MSEEK_MANAGER_NEEDS_REBOOT,
    message: "macOS has not completed the system extension request")

  static let busy = ManagerError(
    result: MSEEK_MANAGER_BUSY, message: "Another system extension request is still pending")

  static let cancelled = ManagerError(
    result: MSEEK_MANAGER_CANCELLED, message: "The system extension request was cancelled")

  static func notSignedIn(_ message: String) -> ManagerError {
    ManagerError(result: MSEEK_MANAGER_NOT_SIGNED_IN, message: message)
  }

  static func notFound(_ message: String) -> ManagerError {
    ManagerError(result: MSEEK_MANAGER_NOT_FOUND, message: message)
  }

  static func quotaExceeded(_ message: String) -> ManagerError {
    ManagerError(result: MSEEK_MANAGER_QUOTA_EXCEEDED, message: message)
  }

  static func unreachable(_ message: String) -> ManagerError {
    ManagerError(result: MSEEK_MANAGER_UNREACHABLE, message: message)
  }
}
