use protocol::{Method, budget::request_timeout, method_of, pb};
use std::time::Duration;

#[test]
fn budget_table_per_method() {
    let mut request = pb::Request::default();
    assert_eq!(method_of(&request), None);
    macro_rules! check {
        ($($name:ident: $seconds:literal),* $(,)?) => {$(
            request.method = Some(pb::request::Method::$name(Default::default()));
            assert_eq!(method_of(&request), Some(Method::$name));
            assert_eq!(request_timeout(Method::$name), Duration::from_secs($seconds), stringify!($name));
        )*};
    }
    check! {
        GetInfo: 15, Claim: 30, Validate: 60, Start: 60, Reload: 60, Stop: 30,
        SetSystemProxy: 30, GetStatus: 15, SetMode: 15, ListGroups: 15, GetGroup: 15,
        SelectProxy: 15, HealthCheck: 120, TestDelay: 120, ListProviders: 15,
        UpdateProvider: 120, ListRules: 15, CloseConnection: 15, CloseAllConnections: 15,
        FlushFakeIp: 15, FlushDnsCache: 15, SubscribeLogs: 15, SubscribeTraffic: 15,
        SubscribeConnections: 15, PollEvents: 15, Unsubscribe: 15, InspectSource: 60,
        MatchRule: 60, RegisterWarp: 120, ListVpnGate: 75, GetMeshStatus: 15,
        LoginMesh: 30,
    }
}
