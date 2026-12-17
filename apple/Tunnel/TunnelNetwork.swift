import NetworkExtension

struct TunnelNetwork: Decodable {
  let ipv4Address: String
  let ipv4SubnetMask: String
  let ipv6Address: String
  let ipv6PrefixLength: Int
  let dnsServer: String
  let mtu: Int

  func settings() -> NEPacketTunnelNetworkSettings {
    let settings = NEPacketTunnelNetworkSettings(tunnelRemoteAddress: "127.0.0.1")
    let ipv4Settings = NEIPv4Settings(addresses: [ipv4Address], subnetMasks: [ipv4SubnetMask])
    ipv4Settings.includedRoutes = [NEIPv4Route.default()]
    settings.ipv4Settings = ipv4Settings
    let ipv6Settings = NEIPv6Settings(
      addresses: [ipv6Address], networkPrefixLengths: [NSNumber(value: ipv6PrefixLength)])
    ipv6Settings.includedRoutes = [NEIPv6Route.default()]
    settings.ipv6Settings = ipv6Settings
    let dnsSettings = NEDNSSettings(servers: [dnsServer])
    dnsSettings.matchDomains = [""]
    settings.dnsSettings = dnsSettings
    settings.mtu = NSNumber(value: mtu)
    return settings
  }
}
