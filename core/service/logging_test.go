package main

import (
	"io"
	"testing"
	"time"

	"github.com/metacubex/mihomo/log"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/engine"
	"github.com/sirupsen/logrus"
)

func TestServiceLogsStayOnEventStream(t *testing.T) {
	defer logrus.SetOutput(logrus.StandardLogger().Out)
	silenceMihomo()
	if logrus.StandardLogger().Out != io.Discard {
		t.Fatal("logrus output enabled")
	}
	events := make(chan struct{}, 1)
	stop := new(engine.Engine).WatchLogs(func(entry *controlpb.LogEntry) {
		if entry.Message == "service log test" {
			events <- struct{}{}
		}
	})
	defer stop()
	log.Infoln("service log test")
	select {
	case <-events:
	case <-time.After(time.Second):
		t.Fatal("missing log event")
	}
}
