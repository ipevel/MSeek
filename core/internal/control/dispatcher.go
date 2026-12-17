package control

import (
	"context"
	"errors"
	"fmt"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"google.golang.org/protobuf/encoding/protowire"
	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/admission"
	"github.com/ipevel/MSeek/core/internal/compose"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/engine"
	"github.com/ipevel/MSeek/core/internal/frame"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/peer"
	"github.com/ipevel/MSeek/core/internal/product"
	"github.com/ipevel/MSeek/core/internal/sysproxy"
	"github.com/ipevel/MSeek/core/internal/warp"
)

const (
	CodeInvalidRequest       = "invalid_request"
	CodeUnsupportedVersion   = "unsupported_protocol_version"
	CodeUnsupportedMethod    = "unsupported_method"
	CodeNotImplemented       = "not_implemented"
	CodeInvalidConfig        = "invalid_config"
	CodeBusy                 = "busy"
	CodeNotRunning           = "not_running"
	CodeAlreadyRunning       = "already_running"
	CodeApplyFailed          = "apply_failed"
	CodeUnknownSubscription  = "unknown_subscription"
	CodeTooManySubscriptions = "too_many_subscriptions"
	CodeOperationFailed      = "operation_failed"
	CodeNotClaimed           = "not_claimed"
	CodeOwnedByOtherUser     = "owned_by_other_user"
	CodeServiceRestarting    = "service_restarting"
	CodeResponseTooLarge     = "response_too_large"
	codeInternal             = "internal_error"

	CodeInboundFailed             = "inbound_failed"
	CodeSystemProxyFailed         = "system_proxy_failed"
	CodeSystemProxyUnavailable    = "system_proxy_unavailable"
	CodeStartedWithoutSystemProxy = "started_without_system_proxy"
	CodeProviderUpdateFailed      = "provider_update_failed"
	CodeMeshLoginFailed           = "mesh_login_failed"
	CodeClaimFailed               = "claim_failed"
	CodeTakeOverFailed            = "take_over_failed"
)

var (
	ErrNotClaimed       = errors.New("the service is not yours; claim it first")
	ErrOwnedByOtherUser = errors.New("another user's tunnel is running")
	ErrRestarting       = errors.New("the service restarts for its new owner; claim again")
)

type Engine interface {
	CoreVersion() string
	State() controlpb.RunState
	Validate(admission.Profile) (*controlpb.CompositionReport, error)
	Start(admission.Profile) (*controlpb.CompositionReport, error)
	Reload(admission.Profile) (*controlpb.CompositionReport, error)
	Stop() error
	Status() *controlpb.GetStatusResponse
	SetMode(controlpb.Mode) error
	ListGroups(sort controlpb.GroupSort, excludeNotSelectable bool) ([]*controlpb.ProxyGroup, error)
	GetGroup(name string, sort controlpb.GroupSort) (*controlpb.ProxyGroup, error)
	SelectProxy(group, proxy string) error
	HealthCheck(ctx context.Context, group string, test controlpb.DelayTest) error
	TestDelay(ctx context.Context, proxy, url string, timeout time.Duration, test controlpb.DelayTest) (uint32, error)
	ListProviders() ([]*controlpb.Provider, error)
	UpdateProvider(kind controlpb.ProviderKind, name string) error
	ListRules() ([]*controlpb.Rule, error)
	CloseConnection(id string) error
	CloseAllConnections() error
	FlushFakeIP() error
	FlushDNSCache() error
	Traffic() *controlpb.TrafficSample
	Connections() *controlpb.ConnectionSnapshot
	WatchLogs(emit func(*controlpb.LogEntry)) (stop func())
	InspectSource(source []byte, infoFilter string) (*controlpb.InspectSourceResponse, error)
	MatchRule(engine.MatchRequest) (*controlpb.MatchRuleResponse, error)
	RegisterWarp(ctx context.Context, via string, request warp.Request) (*controlpb.WarpAccount, error)
	ListVpnGate(ctx context.Context, via string) ([]*controlpb.VpnGateServer, error)
	MeshStatus(ctx context.Context) ([]*controlpb.MeshStatus, error)
	LoginMesh(ctx context.Context, name string) (string, error)
}

type Host interface {
	Ownership(caller peer.Identity) controlpb.Ownership
	Admit(caller peer.Identity) error
	Claim(ctx context.Context, caller peer.Identity) error
	TakeOver(ctx context.Context, caller peer.Identity, stop func() error) error
	Applied(start *controlpb.StartRequest, current func() bool) error
	StopRequested(caller peer.Identity, supersede func()) error
	ResumeAllowed() bool
	RecoveryStatus() (controlpb.RecoveryState, string)
	Stopped() error
	Suspending(controlpb.Mode)
	Suspended() error
	SetSystemProxy(enabled bool) error
	SystemProxyEnabled() bool
}

type Options struct {
	Engine         Engine
	HostMethods    bool
	Development    bool
	Host           Host
	OnUnresponsive func(operation.Failure)
}

type Dispatcher struct {
	engine         Engine
	hostMethods    bool
	development    bool
	host           Host
	operations     *operation.Executor
	reads          *operation.Executor
	intents        *operation.Executor
	stopGeneration atomic.Uint64
	lifetime       context.Context
	closeLifetime  context.CancelFunc
	unresponsive   atomic.Bool
	failOnce       sync.Once
	onUnresponsive func(operation.Failure)
	subscriptions  *subscriptions
}

func New(options Options) *Dispatcher {
	dispatcher := &Dispatcher{
		engine:         options.Engine,
		hostMethods:    options.HostMethods,
		development:    options.Development,
		host:           options.Host,
		onUnresponsive: options.OnUnresponsive,
		subscriptions:  newSubscriptions(options.Engine),
	}
	dispatcher.operations = operation.New(1, dispatcher.fail)
	dispatcher.reads = operation.New(32, dispatcher.fail)
	dispatcher.intents = operation.New(1, dispatcher.fail)
	dispatcher.lifetime, dispatcher.closeLifetime = context.WithCancel(context.Background())
	return dispatcher
}

func (d *Dispatcher) Close() {
	d.closeLifetime()
	d.subscriptions.close()
}

func (d *Dispatcher) Wait() {
	d.operations.Wait()
}

func (d *Dispatcher) Handle(ctx context.Context, caller peer.Identity, payload []byte) []byte {
	if len(payload) > frame.MaxRequestBytes {
		return EncodeFailure(0, CodeInvalidRequest, "request exceeds the size limit")
	}
	var request controlpb.Request
	if err := proto.Unmarshal(payload, &request); err != nil {
		return EncodeFailure(0, CodeInvalidRequest, "malformed request")
	}
	id := request.GetId()
	switch {
	case request.GetProtocolVersion() != product.ProtocolVersion:
		return EncodeFailure(id, CodeUnsupportedVersion, fmt.Sprintf(
			"protocol version %d is not supported; this side speaks %d",
			request.GetProtocolVersion(), product.ProtocolVersion))
	case id == 0:
		return EncodeFailure(0, CodeInvalidRequest, "request id must be non-zero")
	case request.Method == nil:
		return EncodeFailure(id, CodeInvalidRequest, "request names no known method")
	}
	response := encode(id, d.execute(ctx, caller, &request))
	if len(response) > frame.MaxResponseBytes {
		return EncodeFailure(id, CodeResponseTooLarge, fmt.Sprintf(
			"the %s answer takes %d bytes, over the %d-byte limit",
			methodName(&request), len(response), frame.MaxResponseBytes))
	}
	return response
}

func (d *Dispatcher) Refusal(caller peer.Identity) func(head []byte) []byte {
	if d.host == nil {
		return nil
	}
	err := d.host.Admit(caller)
	if err == nil {
		return nil
	}
	return func(head []byte) []byte { return encode(requestID(head), hostFailure(err)) }
}

var requestIDField = (&controlpb.Request{}).ProtoReflect().Descriptor().Fields().ByName("id").Number()

func requestID(head []byte) uint64 {
	for len(head) > 0 {
		number, kind, n := protowire.ConsumeTag(head)
		if n < 0 {
			return 0
		}
		head = head[n:]
		if number == requestIDField && kind == protowire.VarintType {
			id, n := protowire.ConsumeVarint(head)
			if n < 0 {
				return 0
			}
			return id
		}
		if n = protowire.ConsumeFieldValue(number, kind, head); n < 0 {
			return 0
		}
		head = head[n:]
	}
	return 0
}

func (d *Dispatcher) dispatch(ctx context.Context, caller peer.Identity, request *controlpb.Request) *controlpb.Response {
	switch request.Method.(type) {
	case *controlpb.Request_GetInfo:
		return &controlpb.Response{Result: &controlpb.Response_GetInfo{GetInfo: d.info(caller)}}
	case *controlpb.Request_Claim:
		if !d.hostMethods {
			return failure(CodeUnsupportedMethod, "claim is only served by the Windows service")
		}
		takeOver := request.GetClaim().GetTakeOver()
		return d.claim(ctx, caller, takeOver)
	}
	if d.host != nil {
		if err := d.host.Admit(caller); err != nil {
			return hostFailure(err)
		}
	}
	if err := d.operationActive(ctx); err != nil {
		return engineFailure(err)
	}
	if d.engine == nil {
		return failure(CodeNotClaimed, ErrNotClaimed.Error())
	}
	switch method := request.Method.(type) {
	case *controlpb.Request_SetSystemProxy:
		if !d.hostMethods {
			return failure(CodeUnsupportedMethod, "set_system_proxy is only served by the Windows service")
		}
		return d.hostMethod(ctx, request)
	case *controlpb.Request_Validate, *controlpb.Request_Start, *controlpb.Request_Stop:
		return d.hostMethod(ctx, request)
	case *controlpb.Request_Reload:
		return d.reload(ctx, method.Reload)
	default:
		return d.coreMethod(ctx, caller, request)
	}
}

func (d *Dispatcher) hostMethod(ctx context.Context, request *controlpb.Request) *controlpb.Response {
	switch method := request.Method.(type) {
	case *controlpb.Request_Validate:
		validate := method.Validate
		profile := admission.Profile{
			Config:      []byte(validate.GetConfigYaml()),
			Composition: compose.FromMessage(validate.GetComposition()),
			Overrides:   overrides(validate.GetOverrides()),
		}
		return d.applied(d.engine.Validate(profile))
	case *controlpb.Request_Start:
		if !d.currentIntent(ctx) {
			return engineFailure(context.Canceled)
		}
		start := method.Start
		profile, response := d.profile(start.GetConfigYaml(), start.GetComposition(), start.GetOverrides(), start.GetOptions())
		if response != nil {
			return response
		}
		report, err := d.engine.Start(profile)
		if err := d.operationActive(ctx); err != nil {
			return engineFailure(err)
		}
		if err == nil {
			err = d.commitApplied(ctx, start)
		}
		return d.applied(report, err)
	case *controlpb.Request_Stop:
		err := d.engine.Stop()
		if err := d.operationActive(ctx); err != nil {
			return engineFailure(err)
		}
		if err == nil && d.host != nil {
			err = coded(CodeSystemProxyFailed, d.host.Stopped())
		}
		if intent, ok := ctx.Value(intentKey{}).(requestIntent); ok {
			err = errors.Join(err, intent.stopError)
		}
		return d.result(err)
	case *controlpb.Request_SetSystemProxy:
		return d.systemProxy(method.SetSystemProxy.GetEnabled())
	}
	return failure(codeInternal, "unrouted host method")
}

func (d *Dispatcher) claim(ctx context.Context, caller peer.Identity, takeOver bool) *controlpb.Response {
	if err := d.operationActive(ctx); err != nil {
		return engineFailure(err)
	}
	switch {
	case d.development:
		return empty()
	case d.host == nil:
		return failure(CodeNotImplemented, "claim is not implemented by this host")
	}
	var err error
	if takeOver {
		err = coded(CodeTakeOverFailed, d.host.TakeOver(ctx, caller, func() error {
			if err := d.engine.Stop(); err != nil {
				return err
			}
			return d.operationActive(ctx)
		}))
	} else {
		err = coded(CodeClaimFailed, d.host.Claim(ctx, caller))
	}
	if err != nil {
		return hostFailure(err)
	}
	return empty()
}

func (d *Dispatcher) reload(ctx context.Context, reload *controlpb.ReloadRequest) *controlpb.Response {
	if !d.currentIntent(ctx) {
		return engineFailure(context.Canceled)
	}
	profile, response := d.profile(reload.GetConfigYaml(), reload.GetComposition(), reload.GetOverrides(), reload.GetOptions())
	if response != nil {
		return response
	}
	report, err := d.engine.Reload(profile)
	if err := d.operationActive(ctx); err != nil {
		return engineFailure(err)
	}
	if err == nil {
		err = d.commitApplied(ctx, asStart(reload))
	}
	return d.applied(report, err)
}

func asStart(reload *controlpb.ReloadRequest) *controlpb.StartRequest {
	start := &controlpb.StartRequest{Overrides: reload.GetOverrides(), Options: reload.GetOptions()}
	switch source := reload.GetSource().(type) {
	case *controlpb.ReloadRequest_ConfigYaml:
		start.Source = &controlpb.StartRequest_ConfigYaml{ConfigYaml: source.ConfigYaml}
	case *controlpb.ReloadRequest_Composition:
		start.Source = &controlpb.StartRequest_Composition{Composition: source.Composition}
	}
	return start
}

func (d *Dispatcher) Running() bool {
	if d.engine == nil {
		return false
	}
	switch d.engine.State() {
	case controlpb.RunState_RUN_STATE_STOPPED, controlpb.RunState_RUN_STATE_FAILED:
		return false
	}
	return true
}

func (d *Dispatcher) ResumeContext(ctx context.Context, start *controlpb.StartRequest) error {
	return d.runLifecycle(ctx, "start", func(work context.Context) error { return d.resume(work, start) })
}

func (d *Dispatcher) resume(ctx context.Context, start *controlpb.StartRequest) error {
	if !d.currentIntent(ctx) || d.host == nil || !d.host.ResumeAllowed() {
		return nil
	}
	if d.Running() {
		return nil
	}
	profile, response := d.profile(start.GetConfigYaml(), start.GetComposition(), start.GetOverrides(), start.GetOptions())
	if response != nil {
		return errors.New(response.GetError().GetMessage())
	}
	if _, err := d.engine.Start(profile); err != nil {
		return err
	}
	if err := d.operationActive(ctx); err != nil {
		return err
	}
	return d.commitApplied(ctx, start)
}

func (d *Dispatcher) SuspendContext(ctx context.Context) error {
	return d.runLifecycle(ctx, "stop", func(work context.Context) error {
		if d.Running() && d.host != nil {
			d.host.Suspending(d.engine.Status().GetMode())
		}
		if err := d.operationActive(work); err != nil {
			return err
		}
		if err := d.engine.Stop(); err != nil {
			return err
		}
		if err := d.operationActive(work); err != nil {
			return err
		}
		return d.host.Suspended()
	})
}

func (d *Dispatcher) applied(report *controlpb.CompositionReport, err error) *controlpb.Response {
	if err != nil || report == nil {
		return d.result(err)
	}
	return &controlpb.Response{Result: &controlpb.Response_Composition{Composition: report}}
}

func overrides(sources []string) [][]byte {
	out := make([][]byte, len(sources))
	for i, source := range sources {
		out[i] = []byte(source)
	}
	return out
}

func (d *Dispatcher) profile(configYAML string, source *controlpb.Composition, overrideYAML []string, options *controlpb.RunOptions) (admission.Profile, *controlpb.Response) {
	run, response := runOptions(options)
	if response != nil {
		return admission.Profile{}, response
	}
	if options.GetSystemProxyEnabled() {
		if response := d.systemProxyServed(); response != nil {
			return admission.Profile{}, response
		}
	}
	return admission.Profile{
		Config:      []byte(configYAML),
		Composition: compose.FromMessage(source),
		Overrides:   overrides(overrideYAML),
		Options:     run,
	}, nil
}

var tunStacks = map[controlpb.TunStack]string{
	controlpb.TunStack_TUN_STACK_UNSPECIFIED: "",
	controlpb.TunStack_TUN_STACK_SYSTEM:      "system",
	controlpb.TunStack_TUN_STACK_MIPS:        "mips",
	controlpb.TunStack_TUN_STACK_GVISOR:      "gvisor",
	controlpb.TunStack_TUN_STACK_MIXED:       "mixed",
}

func runOptions(options *controlpb.RunOptions) (admission.RunOptions, *controlpb.Response) {
	if options.GetMixedPort() > 0xffff {
		return admission.RunOptions{}, failure(CodeInvalidRequest, "mixed_port must be a TCP port")
	}
	stack, ok := tunStacks[options.GetTunStack()]
	if !ok {
		return admission.RunOptions{}, failure(CodeInvalidRequest, "unknown TUN stack")
	}
	return admission.RunOptions{
		TUN:       options.GetTunEnabled(),
		MixedPort: uint16(options.GetMixedPort()),
		AllowLAN:  options.GetAllowLan(),
		Stack:     stack,
	}, nil
}

func (d *Dispatcher) systemProxy(enabled bool) *controlpb.Response {
	if !enabled && d.development {
		return empty()
	}
	if response := d.systemProxyServed(); response != nil {
		return response
	}
	err := d.host.SetSystemProxy(enabled)
	if errors.Is(err, sysproxy.ErrUnsupportedDesktop) {
		return failure(CodeSystemProxyUnavailable, err.Error())
	}
	return d.result(coded(CodeSystemProxyFailed, err))
}

func (d *Dispatcher) systemProxyServed() *controlpb.Response {
	switch {
	case !d.hostMethods:
		return failure(CodeUnsupportedMethod, "only the Windows service sets the system proxy")
	case d.development:
		return failure(CodeUnsupportedMethod, "the development server never sets the system proxy")
	case d.host == nil:
		return failure(CodeNotImplemented, "the system proxy is not implemented by this host")
	}
	return nil
}

func (d *Dispatcher) coreMethod(ctx context.Context, caller peer.Identity, request *controlpb.Request) *controlpb.Response {
	switch method := request.Method.(type) {
	case *controlpb.Request_GetStatus:
		status := d.engine.Status()
		if d.host != nil {
			status.SystemProxyEnabled = d.host.SystemProxyEnabled()
			status.RecoveryState, status.RecoveryError = d.host.RecoveryStatus()
		}
		return &controlpb.Response{Result: &controlpb.Response_GetStatus{GetStatus: status}}
	case *controlpb.Request_SetMode:
		return d.result(d.engine.SetMode(method.SetMode.GetMode()))
	case *controlpb.Request_ListGroups:
		sort := method.ListGroups.GetSort()
		if !knownSort(sort) {
			return failure(CodeInvalidRequest, "unknown group sort")
		}
		groups, err := d.engine.ListGroups(sort, method.ListGroups.GetExcludeNotSelectable())
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_ListGroups{ListGroups: &controlpb.ListGroupsResponse{Groups: groups}}}
	case *controlpb.Request_GetGroup:
		get := method.GetGroup
		if get.GetName() == "" || !knownSort(get.GetSort()) {
			return failure(CodeInvalidRequest, "get_group needs a group name and a known sort")
		}
		group, err := d.engine.GetGroup(get.GetName(), get.GetSort())
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_GetGroup{GetGroup: &controlpb.GetGroupResponse{Group: group}}}
	case *controlpb.Request_SelectProxy:
		selectProxy := method.SelectProxy
		if selectProxy.GetGroup() == "" || selectProxy.GetProxy() == "" {
			return failure(CodeInvalidRequest, "select_proxy needs a group and a proxy")
		}
		return d.result(d.engine.SelectProxy(selectProxy.GetGroup(), selectProxy.GetProxy()))
	case *controlpb.Request_HealthCheck:
		return d.result(d.engine.HealthCheck(ctx, method.HealthCheck.GetGroup(), method.HealthCheck.GetTest()))
	case *controlpb.Request_TestDelay:
		test := method.TestDelay
		if test.GetProxy() == "" {
			return failure(CodeInvalidRequest, "test_delay needs a proxy")
		}
		timeout := time.Duration(test.GetTimeoutMs()) * time.Millisecond
		delay, err := d.engine.TestDelay(ctx, test.GetProxy(), test.GetTestUrl(), timeout, test.GetTest())
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_TestDelay{TestDelay: &controlpb.TestDelayResponse{DelayMs: delay}}}
	case *controlpb.Request_ListProviders:
		providers, err := d.engine.ListProviders()
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_ListProviders{ListProviders: &controlpb.ListProvidersResponse{Providers: providers}}}
	case *controlpb.Request_UpdateProvider:
		update := method.UpdateProvider
		if update.GetName() == "" {
			return failure(CodeInvalidRequest, "update_provider needs a provider name")
		}
		return d.result(coded(CodeProviderUpdateFailed, d.engine.UpdateProvider(update.GetKind(), update.GetName())))
	case *controlpb.Request_ListRules:
		rules, err := d.engine.ListRules()
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_ListRules{ListRules: &controlpb.ListRulesResponse{Rules: rules}}}
	case *controlpb.Request_CloseConnection:
		if method.CloseConnection.GetId() == "" {
			return failure(CodeInvalidRequest, "close_connection needs a connection id")
		}
		return d.result(d.engine.CloseConnection(method.CloseConnection.GetId()))
	case *controlpb.Request_CloseAllConnections:
		return d.result(d.engine.CloseAllConnections())
	case *controlpb.Request_FlushFakeIp:
		return d.result(d.engine.FlushFakeIP())
	case *controlpb.Request_FlushDnsCache:
		return d.result(d.engine.FlushDNSCache())
	case *controlpb.Request_SubscribeLogs:
		level := method.SubscribeLogs.GetLevel()
		if level == controlpb.LogLevel_LOG_LEVEL_UNSPECIFIED {
			level = controlpb.LogLevel_LOG_LEVEL_INFO
		}
		if _, ok := controlpb.LogLevel_name[int32(level)]; !ok {
			return failure(CodeInvalidRequest, "unknown log level")
		}
		return d.subscribe(ctx, caller, topicLogs, level)
	case *controlpb.Request_SubscribeTraffic:
		return d.subscribe(ctx, caller, topicTraffic, 0)
	case *controlpb.Request_SubscribeConnections:
		return d.subscribe(ctx, caller, topicConnections, 0)
	case *controlpb.Request_PollEvents:
		poll := method.PollEvents
		events, dropped, err := d.subscriptions.poll(caller, poll.GetSubscriptionId(), poll.GetMaxEvents())
		if err != nil {
			return subscriptionFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_PollEvents{PollEvents: &controlpb.PollEventsResponse{
			Events:  events,
			Dropped: dropped,
		}}}
	case *controlpb.Request_Unsubscribe:
		if err := d.subscriptions.unsubscribe(caller, method.Unsubscribe.GetSubscriptionId()); err != nil {
			return subscriptionFailure(err)
		}
		return empty()
	case *controlpb.Request_InspectSource:
		inspect := method.InspectSource
		inspection, err := d.engine.InspectSource([]byte(inspect.GetYaml()), inspect.GetInfoFilter())
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_InspectSource{InspectSource: inspection}}
	case *controlpb.Request_MatchRule:
		return d.matchRule(method.MatchRule)
	case *controlpb.Request_RegisterWarp:
		return d.registerWarp(ctx, method.RegisterWarp)
	case *controlpb.Request_ListVpnGate:
		if method.ListVpnGate.GetVia() == "" {
			return failure(CodeInvalidRequest, "list_vpngate needs the via group")
		}
		servers, err := d.engine.ListVpnGate(ctx, method.ListVpnGate.GetVia())
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_ListVpnGate{ListVpnGate: &controlpb.ListVpnGateResponse{Servers: servers}}}
	case *controlpb.Request_GetMeshStatus:
		statuses, err := d.engine.MeshStatus(ctx)
		if err != nil {
			return engineFailure(err)
		}
		return &controlpb.Response{Result: &controlpb.Response_GetMeshStatus{GetMeshStatus: &controlpb.GetMeshStatusResponse{Networks: statuses}}}
	case *controlpb.Request_LoginMesh:
		return d.loginMesh(ctx, method.LoginMesh)
	}
	return failure(CodeNotImplemented, methodName(request)+" is not implemented")
}

func (d *Dispatcher) registerWarp(ctx context.Context, register *controlpb.RegisterWarpRequest) *controlpb.Response {
	switch _, known := controlpb.WarpProtocol_name[int32(register.GetProtocol())]; {
	case register.GetVia() == "":
		return failure(CodeInvalidRequest, "register_warp needs the via group")
	case !known:
		return failure(CodeInvalidRequest, "unknown WARP protocol")
	case (register.GetDeviceId() == "") != (register.GetToken() == ""):
		return failure(CodeInvalidRequest, "an existing WARP device needs both its id and its token")
	}
	account, err := d.engine.RegisterWarp(ctx, register.GetVia(), warp.Request{
		Protocol: register.GetProtocol(),
		DeviceID: register.GetDeviceId(),
		Token:    register.GetToken(),
	})
	if err != nil {
		return engineFailure(err)
	}
	return &controlpb.Response{Result: &controlpb.Response_RegisterWarp{RegisterWarp: &controlpb.RegisterWarpResponse{Account: account}}}
}

func (d *Dispatcher) loginMesh(ctx context.Context, login *controlpb.LoginMeshRequest) *controlpb.Response {
	if login.GetName() == "" {
		return failure(CodeInvalidRequest, "login_mesh needs the outbound's name")
	}
	url, err := d.engine.LoginMesh(ctx, login.GetName())
	if err != nil {
		return engineFailure(coded(CodeMeshLoginFailed, err))
	}
	return &controlpb.Response{Result: &controlpb.Response_LoginMesh{LoginMesh: &controlpb.LoginMeshResponse{LoginUrl: url}}}
}

func (d *Dispatcher) matchRule(match *controlpb.MatchRuleRequest) *controlpb.Response {
	request := engine.MatchRequest{Host: match.GetHost(), Port: 443, UDP: match.GetNetwork() == "udp"}
	switch port := match.GetPort(); {
	case port > 0xffff:
		return failure(CodeInvalidRequest, "match_rule needs a TCP or UDP port")
	case port != 0:
		request.Port = uint16(port)
	}
	if network := match.GetNetwork(); network != "" && network != "tcp" && network != "udp" {
		return failure(CodeInvalidRequest, "match_rule's network is tcp or udp")
	}
	if match.Source != nil {
		profile, response := d.draftProfile(match.GetConfigYaml(), match.GetComposition(), match.GetOverrides(), nil)
		if response != nil {
			return response
		}
		request.Draft = &profile
	}
	matched, err := d.engine.MatchRule(request)
	if err != nil {
		return engineFailure(err)
	}
	return &controlpb.Response{Result: &controlpb.Response_MatchRule{MatchRule: matched}}
}

func (d *Dispatcher) draftProfile(configYAML string, source *controlpb.Composition, overrideYAML []string, options *controlpb.RunOptions) (admission.Profile, *controlpb.Response) {
	run, response := runOptions(options)
	if response != nil {
		return admission.Profile{}, response
	}
	return admission.Profile{
		Config:      []byte(configYAML),
		Composition: compose.FromMessage(source),
		Overrides:   overrides(overrideYAML),
		Options:     run,
	}, nil
}

func (d *Dispatcher) subscribe(ctx context.Context, caller peer.Identity, kind topic, level controlpb.LogLevel) *controlpb.Response {
	id, err := d.subscriptions.subscribe(connectionContext(ctx), caller, kind, level)
	if err != nil {
		return subscriptionFailure(err)
	}
	return &controlpb.Response{Result: &controlpb.Response_Subscribe{Subscribe: &controlpb.SubscribeResponse{SubscriptionId: id}}}
}

func knownSort(sort controlpb.GroupSort) bool {
	_, ok := controlpb.GroupSort_name[int32(sort)]
	return ok
}

func (d *Dispatcher) info(caller peer.Identity) *controlpb.GetInfoResponse {
	info := &controlpb.GetInfoResponse{
		ProtocolVersion: product.ProtocolVersion,
		ServiceVersion:  product.Version,
		CoreVersion:     engine.Version(),
		State:           controlpb.RunState_RUN_STATE_STOPPED,
	}
	if d.engine != nil {
		info.CoreVersion, info.State = d.engine.CoreVersion(), d.engine.State()
	}
	switch {
	case d.host != nil:
		info.Ownership = d.host.Ownership(caller)
	case d.development:
		info.Ownership = controlpb.Ownership_OWNERSHIP_CALLER
	case d.hostMethods:
		info.Ownership = controlpb.Ownership_OWNERSHIP_AVAILABLE
	}
	return info
}

func (d *Dispatcher) result(err error) *controlpb.Response {
	if err != nil {
		return engineFailure(err)
	}
	return empty()
}

type codedError struct {
	code string
	err  error
}

func (e codedError) Error() string { return e.err.Error() }

func (e codedError) Unwrap() error { return e.err }

func coded(code string, err error) error {
	if err == nil {
		return nil
	}
	return codedError{code: code, err: err}
}

func engineFailure(err error) *controlpb.Response {
	var inbound *engine.InboundError
	if errors.As(err, &inbound) {
		response := failure(CodeInboundFailed, strings.Join(inbound.Missing, ", "))
		response.GetError().Retryable = true
		return response
	}
	for _, known := range []struct {
		sentinel  error
		code      string
		retryable bool
	}{
		{context.DeadlineExceeded, CodeTimeout, true},
		{context.Canceled, CodeCancelled, true},
		{operation.ErrUnresponsive, CodeUnresponsive, true},
		{engine.ErrInvalidConfig, CodeInvalidConfig, false},
		{engine.ErrBusy, CodeBusy, true},
		{engine.ErrNotRunning, CodeNotRunning, false},
		{engine.ErrAlreadyRunning, CodeAlreadyRunning, false},
		{engine.ErrUnsupported, CodeUnsupportedMethod, false},
		{engine.ErrInvalidArgument, CodeInvalidRequest, false},
		{engine.ErrApplyFailed, CodeApplyFailed, true},
	} {
		if errors.Is(err, known.sentinel) {
			response := failure(known.code, strings.TrimPrefix(err.Error(), known.sentinel.Error()+": "))
			response.GetError().Retryable = known.retryable
			return response
		}
	}
	code := CodeOperationFailed
	var marked codedError
	if errors.As(err, &marked) {
		code = marked.code
	}
	response := failure(code, err.Error())
	response.GetError().Retryable = true
	return response
}

func hostFailure(err error) *controlpb.Response {
	switch {
	case errors.Is(err, ErrNotClaimed):
		return failure(CodeNotClaimed, err.Error())
	case errors.Is(err, ErrOwnedByOtherUser):
		return failure(CodeOwnedByOtherUser, err.Error())
	case errors.Is(err, ErrRestarting):
		response := failure(CodeServiceRestarting, err.Error())
		response.GetError().Retryable = true
		return response
	}
	return engineFailure(err)
}

func subscriptionFailure(err error) *controlpb.Response {
	if errors.Is(err, errTooManySubscriptions) {
		response := failure(CodeTooManySubscriptions, err.Error())
		response.GetError().Retryable = true
		return response
	}
	return failure(CodeUnknownSubscription, err.Error())
}

func methodName(request *controlpb.Request) string {
	message := request.ProtoReflect()
	field := message.WhichOneof(message.Descriptor().Oneofs().ByName("method"))
	if field == nil {
		return "request"
	}
	return string(field.Name())
}

func empty() *controlpb.Response {
	return &controlpb.Response{Result: &controlpb.Response_Empty{Empty: &controlpb.Empty{}}}
}

func failure(code string, message string) *controlpb.Response {
	return &controlpb.Response{Result: &controlpb.Response_Error{Error: &controlpb.Error{
		Code:    code,
		Message: strings.ToValidUTF8(message, "�"),
	}}}
}

func EncodeFailure(id uint64, code string, message string) []byte {
	return encode(id, failure(code, message))
}

func encode(id uint64, response *controlpb.Response) []byte {
	response.ProtocolVersion = product.ProtocolVersion
	response.Id = id
	payload, err := proto.Marshal(response)
	if err != nil {
		payload, _ = proto.Marshal(&controlpb.Response{
			ProtocolVersion: product.ProtocolVersion,
			Id:              id,
			Result:          &controlpb.Response_Error{Error: &controlpb.Error{Code: codeInternal}},
		})
	}
	return payload
}
