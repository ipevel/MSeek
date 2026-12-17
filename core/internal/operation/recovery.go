package operation

import (
	"context"
	"fmt"
	"log/slog"
	"time"
)

func Terminate(failure Failure) {
	time.AfterFunc(250*time.Millisecond, func() {
		panic(fmt.Sprintf("core watchdog: %s did not finish within its deadline", failure.Method))
	})
	slog.Error("core watchdog expired; terminating host", "operation", failure.Method)
}

func Guard(method string, limit time.Duration, fail func(Failure)) func() {
	timer := time.AfterFunc(limit, func() { fail(Failure{Method: method, Cause: context.DeadlineExceeded}) })
	return func() { timer.Stop() }
}
