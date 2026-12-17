package operation

import (
	"context"
	"errors"
	"sync"
	"sync/atomic"
	"time"
)

var ErrUnresponsive = errors.New("the core is unresponsive; its host must recover")

func Check(ctx context.Context) error {
	if err := ctx.Err(); err != nil {
		return err
	}
	if deadline, ok := ctx.Deadline(); ok && !time.Now().Before(deadline) {
		return context.DeadlineExceeded
	}
	return nil
}

type Gate struct {
	once sync.Once
	free chan struct{}
}

func (g *Gate) Lock(ctx context.Context) error {
	g.once.Do(func() { g.free = make(chan struct{}, 1) })
	if err := Check(ctx); err != nil {
		return err
	}
	select {
	case g.free <- struct{}{}:
		if err := Check(ctx); err != nil {
			g.Unlock()
			return err
		}
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (g *Gate) Unlock() { <-g.free }

type Failure struct {
	Method string
	Cause  error
}

type Executor struct {
	slots chan struct{}
	bad   atomic.Bool
	once  sync.Once
	hung  func(Failure)
}

func New(concurrency int, hung func(Failure)) *Executor {
	if concurrency < 1 {
		panic("operation concurrency must be positive")
	}
	return &Executor{slots: make(chan struct{}, concurrency), hung: hung}
}

func (e *Executor) Unresponsive() bool { return e.bad.Load() }

func (e *Executor) Wait() {
	for range cap(e.slots) {
		e.slots <- struct{}{}
	}
	for range cap(e.slots) {
		<-e.slots
	}
}

func (e *Executor) Poison(method string, cause error) {
	e.bad.Store(true)
	e.once.Do(func() {
		if e.hung != nil {
			e.hung(Failure{Method: method, Cause: cause})
		}
	})
}

func Run[T any](e *Executor, caller context.Context, method string, limit, grace time.Duration, work func(context.Context) (T, error)) (T, error) {
	var zero T
	if e.Unresponsive() {
		return zero, ErrUnresponsive
	}
	queued, cancelQueue := context.WithTimeout(caller, limit)
	defer cancelQueue()
	if err := Check(queued); err != nil {
		return zero, err
	}
	select {
	case e.slots <- struct{}{}:
	case <-queued.Done():
		return zero, queued.Err()
	}
	if err := Check(queued); err != nil {
		<-e.slots
		return zero, err
	}
	if e.Unresponsive() {
		<-e.slots
		return zero, ErrUnresponsive
	}
	deadline, _ := queued.Deadline()
	ctx, cancelWork := context.WithDeadline(context.WithoutCancel(caller), deadline)
	type outcome struct {
		value T
		err   error
	}
	done := make(chan outcome, 1)
	var started, finished atomic.Bool
	watchdog := time.AfterFunc(time.Until(deadline)+grace, func() {
		if started.Load() && !finished.Load() {
			e.Poison(method, context.DeadlineExceeded)
		}
	})
	go func() {
		defer func() { <-e.slots }()
		defer cancelWork()
		defer watchdog.Stop()
		if err := Check(ctx); err != nil {
			finished.Store(true)
			done <- outcome{err: err}
			return
		}
		started.Store(true)
		value, err := work(ctx)
		if timeout := Check(ctx); timeout != nil {
			if grace == 0 {
				e.Poison(method, timeout)
			}
			finished.Store(true)
			done <- outcome{err: timeout}
			return
		}
		finished.Store(true)
		done <- outcome{value, err}
	}()
	select {
	case result := <-done:
		return result.value, result.err
	case <-ctx.Done():
		select {
		case result := <-done:
			return result.value, result.err
		default:
		}
		if grace == 0 && started.Load() && !finished.Load() {
			e.Poison(method, ctx.Err())
		}
		return zero, ctx.Err()
	case <-caller.Done():
		return zero, caller.Err()
	}
}
