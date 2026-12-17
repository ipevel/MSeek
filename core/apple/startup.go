//go:build cgo

package main

import (
	"context"
	"sync/atomic"
	"time"

	"github.com/ipevel/MSeek/core/internal/operation"
)

func guardInitialConfiguration(limit time.Duration, running func() bool, fail func(operation.Failure)) (touch func(), stop func()) {
	var finished atomic.Bool
	started := time.Now()
	var lastContact atomic.Int64
	var timer *time.Timer
	var check func()
	check = func() {
		if finished.Load() {
			return
		}
		idle := time.Since(started) - time.Duration(lastContact.Load())
		if idle < limit {
			timer.Reset(limit - idle)
			return
		}
		if finished.CompareAndSwap(false, true) && !running() {
			fail(operation.Failure{Method: "await_initial_configuration", Cause: context.DeadlineExceeded})
		}
	}
	timer = time.AfterFunc(limit, check)
	return func() { lastContact.Store(time.Since(started).Nanoseconds()) }, func() {
		finished.Store(true)
		timer.Stop()
	}
}
