package control

import (
	"context"
	"errors"
	"time"

	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/peer"
)

type intentKey struct{}

type requestIntent struct {
	generation uint64
	stopError  error
}

func (d *Dispatcher) prepareStop(ctx context.Context, caller peer.Identity) (requestIntent, error) {
	return operation.Run(d.intents, ctx, "record_stop", 5*time.Second, 0,
		func(work context.Context) (requestIntent, error) {
			if tooLate(work, minimumWork) {
				return requestIntent{}, context.DeadlineExceeded
			}
			if d.host == nil {
				return requestIntent{generation: d.stopGeneration.Add(1)}, nil
			}
			var generation uint64
			keepError := d.host.StopRequested(caller, func() { generation = d.stopGeneration.Add(1) })
			if errors.Is(keepError, ErrNotClaimed) || errors.Is(keepError, ErrOwnedByOtherUser) || errors.Is(keepError, ErrRestarting) {
				return requestIntent{}, keepError
			}
			return requestIntent{generation: generation, stopError: keepError}, nil
		})
}

func (d *Dispatcher) currentIntent(ctx context.Context) bool {
	intent, ok := ctx.Value(intentKey{}).(requestIntent)
	return !ok || intent.generation == d.stopGeneration.Load()
}

func (d *Dispatcher) operationActive(ctx context.Context) error {
	if d.unresponsive.Load() {
		return operation.ErrUnresponsive
	}
	return operation.Check(ctx)
}

func (d *Dispatcher) commitApplied(ctx context.Context, start *controlpb.StartRequest) error {
	if err := d.operationActive(ctx); err != nil {
		return err
	}
	current := func() bool { return d.currentIntent(ctx) }
	var err error
	if d.host != nil && current() {
		err = coded(CodeStartedWithoutSystemProxy, d.host.Applied(start, current))
	}
	if current() {
		return err
	}
	if err := d.engine.Stop(); err != nil {
		return err
	}
	if d.host != nil {
		if err := d.host.Stopped(); err != nil {
			return coded(CodeSystemProxyFailed, err)
		}
	}
	return context.Canceled
}
