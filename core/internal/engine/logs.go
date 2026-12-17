package engine

import (
	"time"

	"github.com/metacubex/mihomo/log"

	"github.com/ipevel/MSeek/core/internal/controlpb"
)

func (e *Engine) WatchLogs(emit func(*controlpb.LogEntry)) (stop func()) {
	subscription := log.Subscribe()
	done := make(chan struct{})
	go func() {
		defer close(done)
		for event := range subscription {
			emit(&controlpb.LogEntry{
				Level:      logLevelToProto(event.LogLevel),
				Message:    event.Payload,
				TimeUnixMs: uint64(time.Now().UnixMilli()),
			})
		}
	}()
	return func() {
		log.UnSubscribe(subscription)
		<-done
	}
}

func logLevelToProto(level log.LogLevel) controlpb.LogLevel {
	switch level {
	case log.DEBUG:
		return controlpb.LogLevel_LOG_LEVEL_DEBUG
	case log.INFO:
		return controlpb.LogLevel_LOG_LEVEL_INFO
	case log.WARNING:
		return controlpb.LogLevel_LOG_LEVEL_WARNING
	case log.ERROR:
		return controlpb.LogLevel_LOG_LEVEL_ERROR
	}
	return controlpb.LogLevel_LOG_LEVEL_UNSPECIFIED
}
