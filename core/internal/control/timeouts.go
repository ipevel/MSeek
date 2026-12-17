package control

import (
	"context"
	"sync"
	"time"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/peer"
)

const (
	CodeTimeout      = "timeout"
	CodeCancelled    = "cancelled"
	CodeUnresponsive = "core_unresponsive"
)

type connectionKey struct{}

const minimumWork = time.Second

var minimumApply = 20 * time.Second

func minimum(method string) time.Duration {
	switch method {
	case "start", "reload":
		return minimumApply
	}
	return minimumWork
}

func tooLate(work context.Context, least time.Duration) bool {
	deadline, ok := work.Deadline()
	return ok && time.Until(deadline) < least
}

func hostBudget(method string) time.Duration {
	switch method {
	case "validate", "start", "reload", "inspect_source", "match_rule":
		return 55 * time.Second
	case "stop", "claim", "set_system_proxy", "login_mesh":
		return 25 * time.Second
	case "health_check", "test_delay", "update_provider", "register_warp":
		return 110 * time.Second
	case "list_vpn_gate":
		return 70 * time.Second
	default:
		return 12 * time.Second
	}
}

func requestBudget(request *controlpb.Request) time.Duration {
	budget := hostBudget(methodName(request))
	if milliseconds := request.GetTimeoutMs(); milliseconds != 0 {
		budget = min(budget, time.Duration(milliseconds)*time.Millisecond)
	}
	if deadline := request.GetDeadlineUnixMs(); deadline != 0 {
		budget = min(budget, time.Until(time.UnixMilli(deadline)))
	}
	return budget
}

func serialized(request *controlpb.Request) bool {
	switch request.Method.(type) {
	case *controlpb.Request_Claim, *controlpb.Request_Validate, *controlpb.Request_Start,
		*controlpb.Request_Reload, *controlpb.Request_Stop, *controlpb.Request_SetSystemProxy,
		*controlpb.Request_SetMode, *controlpb.Request_SelectProxy, *controlpb.Request_UpdateProvider,
		*controlpb.Request_CloseConnection, *controlpb.Request_CloseAllConnections,
		*controlpb.Request_FlushFakeIp, *controlpb.Request_FlushDnsCache,
		*controlpb.Request_InspectSource,
		*controlpb.Request_MatchRule:
		return true
	default:
		return false
	}
}

func discardable(request *controlpb.Request) bool {
	switch request.Method.(type) {
	case *controlpb.Request_Validate, *controlpb.Request_InspectSource,
		*controlpb.Request_MatchRule:
		return true
	case *controlpb.Request_Claim:
		return !request.GetClaim().GetTakeOver()
	default:
		return false
	}
}

func (d *Dispatcher) fail(failure operation.Failure) {
	d.unresponsive.Store(true)
	d.failOnce.Do(func() {
		if d.onUnresponsive != nil {
			go d.onUnresponsive(failure)
		}
	})
}

func (d *Dispatcher) schedule(request *controlpb.Request, budget time.Duration) (executor *operation.Executor, margin, grace, least time.Duration) {
	margin = min(5*time.Second, budget/5)
	method := methodName(request)
	late := max(margin, hostBudget(method)-(budget-margin))
	if !serialized(request) {
		return d.reads, margin, late, 0
	}
	if discardable(request) {
		grace = late
	}
	return d.operations, margin, grace, minimum(method)
}

func (d *Dispatcher) execute(callerCtx context.Context, caller peer.Identity, request *controlpb.Request) *controlpb.Response {
	_, stopping := request.Method.(*controlpb.Request_Stop)
	if d.unresponsive.Load() && !stopping {
		return engineFailure(operation.ErrUnresponsive)
	}
	method := methodName(request)
	budget := requestBudget(request)
	executor, margin, grace, least := d.schedule(request, budget)
	if budget <= 0 || budget-margin < least {
		return engineFailure(context.DeadlineExceeded)
	}
	ctx, cancel := context.WithTimeout(callerCtx, budget)
	defer cancel()
	detach := context.AfterFunc(d.lifetime, cancel)
	defer detach()
	if d.lifetime.Err() != nil {
		return engineFailure(context.Canceled)
	}
	intent := requestIntent{generation: d.stopGeneration.Load()}
	if stopping {
		var err error
		intent, err = d.prepareStop(ctx, caller)
		if err != nil {
			return hostFailure(err)
		}
	}
	ctx = context.WithValue(ctx, connectionKey{}, callerCtx)
	ctx = context.WithValue(ctx, intentKey{}, intent)
	response, err := operation.Run(executor, ctx, method, budget-margin, grace,
		func(work context.Context) (*controlpb.Response, error) {
			if d.unresponsive.Load() {
				return nil, operation.ErrUnresponsive
			}
			if least != 0 && tooLate(work, least) {
				return nil, context.DeadlineExceeded
			}
			return d.dispatch(work, caller, request), nil
		})
	if err != nil {
		return engineFailure(err)
	}
	return response
}

func connectionContext(ctx context.Context) context.Context {
	if connection, ok := ctx.Value(connectionKey{}).(context.Context); ok {
		return connection
	}
	return ctx
}

func (d *Dispatcher) runLifecycle(ctx context.Context, method string, run func(context.Context) error) error {
	if d.unresponsive.Load() {
		return operation.ErrUnresponsive
	}
	budget := hostBudget(method)
	queue, withdraw := context.WithCancel(context.WithoutCancel(ctx))
	defer withdraw()
	var mu sync.Mutex
	started := false
	cancel := func() {
		mu.Lock()
		defer mu.Unlock()
		if !started {
			withdraw()
		}
	}
	detach := context.AfterFunc(ctx, cancel)
	defer detach()
	detachLifetime := context.AfterFunc(d.lifetime, cancel)
	defer detachLifetime()
	if ctx.Err() != nil || d.lifetime.Err() != nil {
		return context.Canceled
	}
	queue = context.WithValue(queue, intentKey{}, requestIntent{generation: d.stopGeneration.Load()})
	_, err := operation.Run(d.operations, queue, method, budget-min(5*time.Second, budget/5), 0,
		func(work context.Context) (struct{}, error) {
			mu.Lock()
			started = queue.Err() == nil
			mu.Unlock()
			switch {
			case !started:
				return struct{}{}, context.Canceled
			case d.unresponsive.Load():
				return struct{}{}, operation.ErrUnresponsive
			case tooLate(work, minimum(method)):
				return struct{}{}, context.DeadlineExceeded
			}
			return struct{}{}, run(work)
		})
	return err
}
