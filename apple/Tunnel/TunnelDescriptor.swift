import Darwin

struct TunnelDescriptor {
  let fileDescriptor: Int32
  let interfaceName: String

  static func find() -> TunnelDescriptor? {
    for descriptor: Int32 in 0...1024 {
      if let name = interfaceName(descriptor) {
        return TunnelDescriptor(fileDescriptor: descriptor, interfaceName: name)
      }
    }
    return nil
  }

  private static func interfaceName(_ descriptor: Int32) -> String? {
    let controlLevel: Int32 = 2
    let interfaceNameOption: Int32 = 2
    var buffer = [CChar](repeating: 0, count: Int(IFNAMSIZ))
    var length = socklen_t(buffer.count)
    let name = buffer.withUnsafeMutableBufferPointer { pointer -> String? in
      guard getsockopt(descriptor, controlLevel, interfaceNameOption, pointer.baseAddress, &length) == 0
      else { return nil }
      return String(cString: pointer.baseAddress!)
    }
    guard let name, name.hasPrefix("utun") else { return nil }
    return name
  }
}
