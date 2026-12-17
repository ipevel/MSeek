import Foundation
import MSeekManagerHeader

@_cdecl("mseek_manager_activate")
public func mseekManagerActivate(
  _ timeout: Double, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) { try SystemExtensionRequests.shared.activate(timeout: timeout) }
}

@_cdecl("mseek_manager_deactivate")
public func mseekManagerDeactivate(
  _ timeout: Double, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) { try TunnelController.shared.deactivate(timeout: timeout) }
}

@_cdecl("mseek_manager_configure")
public func mseekManagerConfigure(
  _ includeAllNetworks: Bool, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) { try TunnelController.shared.configure(includeAllNetworks: includeAllNetworks) }
}

@_cdecl("mseek_manager_start")
public func mseekManagerStart(
  _ timeout: Double, _ includeAllNetworks: Bool,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) {
    try TunnelController.shared.start(timeout: timeout, includeAllNetworks: includeAllNetworks)
  }
}

@_cdecl("mseek_manager_stop")
public func mseekManagerStop(
  _ timeout: Double, _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) { try TunnelController.shared.stop(timeout: timeout) }
}

@_cdecl("mseek_manager_status")
public func mseekManagerStatus(
  _ status: UnsafeMutablePointer<Int32>?,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) {
    guard let status else { throw ManagerError.failed("status must not be NULL") }
    status.pointee = MSeekTunnelStatus(try TunnelController.shared.status())
  }
}

@_cdecl("mseek_manager_send")
public func mseekManagerSend(
  _ request: UnsafePointer<UInt8>?, _ requestLength: Int, _ timeout: Double,
  _ response: UnsafeMutablePointer<UnsafeMutablePointer<UInt8>?>?,
  _ responseLength: UnsafeMutablePointer<Int>?,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  response?.pointee = nil
  responseLength?.pointee = 0
  return run(error) {
    guard let response, let responseLength, request != nil || requestLength == 0 else {
      throw ManagerError.failed("request, response and response_length must not be NULL")
    }
    let message = request.map { Data(bytes: $0, count: requestLength) } ?? Data()
    let reply = try TunnelController.shared.send(message, timeout: timeout)
    response.pointee = try copy(reply)
    responseLength.pointee = reply.count
  }
}

@_cdecl("mseek_manager_icloud_status")
public func mseekManagerICloudStatus(
  _ timeout: Double, _ status: UnsafeMutablePointer<Int32>?,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) {
    guard let status else { throw ManagerError.failed("status must not be NULL") }
    status.pointee = MSeekICloudStatus(try CloudBackup.shared.status(timeout: timeout))
  }
}

@_cdecl("mseek_manager_icloud_save")
public func mseekManagerICloudSave(
  _ name: UnsafePointer<CChar>?, _ info: UnsafePointer<CChar>?,
  _ snapshot: UnsafePointer<UInt8>?, _ snapshotLength: Int, _ timeout: Double,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) {
    guard let name, let info, snapshot != nil || snapshotLength == 0 else {
      throw ManagerError.failed("name, info and snapshot must not be NULL")
    }
    let data = snapshot.map { Data(bytes: $0, count: snapshotLength) } ?? Data()
    try CloudBackup.shared.save(
      name: String(cString: name), info: String(cString: info), snapshot: data, timeout: timeout)
  }
}

@_cdecl("mseek_manager_icloud_list")
public func mseekManagerICloudList(
  _ timeout: Double, _ list: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  list?.pointee = nil
  return run(error) {
    guard let list else { throw ManagerError.failed("list must not be NULL") }
    let json = try CloudBackup.shared.list(timeout: timeout)
    guard let copied = strdup(String(decoding: json, as: UTF8.self)) else {
      throw ManagerError.failed("Out of memory for the list")
    }
    list.pointee = copied
  }
}

@_cdecl("mseek_manager_icloud_download")
public func mseekManagerICloudDownload(
  _ name: UnsafePointer<CChar>?, _ timeout: Double,
  _ snapshot: UnsafeMutablePointer<UnsafeMutablePointer<UInt8>?>?,
  _ snapshotLength: UnsafeMutablePointer<Int>?,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  snapshot?.pointee = nil
  snapshotLength?.pointee = 0
  return run(error) {
    guard let name, let snapshot, let snapshotLength else {
      throw ManagerError.failed("name, snapshot and snapshot_length must not be NULL")
    }
    let data = try CloudBackup.shared.download(name: String(cString: name), timeout: timeout)
    snapshot.pointee = try copy(data)
    snapshotLength.pointee = data.count
  }
}

@_cdecl("mseek_manager_icloud_delete")
public func mseekManagerICloudDelete(
  _ name: UnsafePointer<CChar>?, _ timeout: Double,
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?
) -> Int32 {
  run(error) {
    guard let name else { throw ManagerError.failed("name must not be NULL") }
    try CloudBackup.shared.delete(name: String(cString: name), timeout: timeout)
  }
}

@_cdecl("mseek_manager_free")
public func mseekManagerFree(_ pointer: UnsafeMutableRawPointer?) {
  free(pointer)
}

private func run(
  _ error: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?, _ body: () throws -> Void
) -> Int32 {
  error?.pointee = nil
  let failure: ManagerError
  do {
    guard !Thread.isMainThread else {
      throw ManagerError.failed("MSeekManager blocks; call it from a background thread")
    }
    try body()
    return MSeekManagerResult(MSEEK_MANAGER_OK)
  } catch let managerError as ManagerError {
    failure = managerError
  } catch let other {
    failure = ManagerError.failed(other.localizedDescription)
  }
  error?.pointee = strdup(failure.message)
  return MSeekManagerResult(failure.result)
}

private func copy(_ data: Data) throws -> UnsafeMutablePointer<UInt8> {
  guard let buffer = malloc(max(data.count, 1))?.assumingMemoryBound(to: UInt8.self) else {
    throw ManagerError.failed("Out of memory for \(data.count) bytes")
  }
  data.copyBytes(to: buffer, count: data.count)
  return buffer
}

private func same<T>(_: T, _: T) {}

private func checkHeader() {
  same(mseek_manager_activate, mseekManagerActivate)
  same(mseek_manager_deactivate, mseekManagerDeactivate)
  same(mseek_manager_configure, mseekManagerConfigure)
  same(mseek_manager_start, mseekManagerStart)
  same(mseek_manager_stop, mseekManagerStop)
  same(mseek_manager_status, mseekManagerStatus)
  same(mseek_manager_send, mseekManagerSend)
  same(mseek_manager_icloud_status, mseekManagerICloudStatus)
  same(mseek_manager_icloud_save, mseekManagerICloudSave)
  same(mseek_manager_icloud_list, mseekManagerICloudList)
  same(mseek_manager_icloud_download, mseekManagerICloudDownload)
  same(mseek_manager_icloud_delete, mseekManagerICloudDelete)
  same(mseek_manager_free, mseekManagerFree)
}
