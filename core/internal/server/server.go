package server

import (
	"context"
	"errors"
	"io"
	"log/slog"
	"net"
	"sync"
	"time"

	"github.com/ipevel/MSeek/core/internal/frame"
	"github.com/ipevel/MSeek/core/internal/operation"
	"github.com/ipevel/MSeek/core/internal/peer"
)

type Handler interface {
	Handle(ctx context.Context, caller peer.Identity, payload []byte) []byte
}

type Gate interface {
	Refusal(caller peer.Identity) func(head []byte) []byte
}

const (
	maxInFlight        = 16
	maxConnections     = 64
	maxUserConnections = 8
	smallRequestBytes  = 4 << 10
	headBytes          = 64
	logEvery           = time.Minute
)

const acceptRetryDelay = 100 * time.Millisecond

func Serve(ctx context.Context, listener net.Listener, verify peer.Verifier, handler Handler, logger *slog.Logger) error {
	stopAccepting := context.AfterFunc(ctx, func() { listener.Close() })
	defer stopAccepting()
	s := newServer(verify, handler, logger)
	var connections sync.WaitGroup
	defer connections.Wait()
	for {
		conn, err := listener.Accept()
		if err != nil {
			if ctx.Err() != nil {
				return nil
			}
			if errors.Is(err, net.ErrClosed) {
				return err
			}
			logger.Warn("accept control connection", "error", err)
			time.Sleep(acceptRetryDelay)
			continue
		}
		if !s.open() {
			conn.Close()
			s.note(&s.crowded, slog.LevelWarn, "refused a control connection", "reason", "too many connections")
			continue
		}
		connections.Go(func() { s.serve(ctx, conn) })
	}
}

type server struct {
	verify  peer.Verifier
	handler Handler
	gate    Gate
	log     *slog.Logger
	now     func() time.Time

	mu    sync.Mutex
	conns int
	users map[string]int

	rejected, crowded, closed throttle
}

func newServer(verify peer.Verifier, handler Handler, logger *slog.Logger) *server {
	gate, _ := handler.(Gate)
	return &server{verify: verify, handler: handler, gate: gate, log: logger, now: time.Now, users: map[string]int{}}
}

func (s *server) open() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.conns >= maxConnections {
		return false
	}
	s.conns++
	return true
}

func (s *server) close() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.conns--
}

func (s *server) join(user string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.users[user] >= maxUserConnections {
		return false
	}
	s.users[user]++
	return true
}

func (s *server) leave(user string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.users[user]--; s.users[user] == 0 {
		delete(s.users, user)
	}
}

type throttle struct {
	mu      sync.Mutex
	next    time.Time
	skipped int
}

func (t *throttle) allow(now time.Time) (bool, int) {
	t.mu.Lock()
	defer t.mu.Unlock()
	if now.Before(t.next) {
		t.skipped++
		return false, 0
	}
	skipped := t.skipped
	t.next, t.skipped = now.Add(logEvery), 0
	return true, skipped
}

func (s *server) note(t *throttle, level slog.Level, message string, args ...any) {
	ok, skipped := t.allow(s.now())
	if !ok {
		return
	}
	if skipped != 0 {
		args = append(args, "unlogged", skipped)
	}
	s.log.Log(context.Background(), level, message, args...)
}

func (s *server) serve(ctx context.Context, accepted net.Conn) {
	conn, caller, err := s.verify(accepted)
	if err != nil {
		s.close()
		accepted.Close()
		s.note(&s.rejected, slog.LevelWarn, "rejected control client", "error", err)
		return
	}
	defer conn.Close()
	defer s.close()
	if !s.join(caller.UserID) {
		s.note(&s.crowded, slog.LevelWarn, "refused a control connection", "reason", "too many connections",
			"user", caller.UserID)
		return
	}
	defer s.leave(caller.UserID)
	ctx, cancel := context.WithCancel(ctx)
	context.AfterFunc(ctx, func() { conn.Close() })

	var writes operation.Gate
	var requests sync.WaitGroup
	defer func() {
		cancel()
		requests.Wait()
	}()
	slots := make(chan struct{}, maxInFlight)
	for {
		payload, refused, err := s.read(conn, caller)
		if err != nil {
			if !errors.Is(err, io.EOF) && ctx.Err() == nil {
				s.note(&s.closed, slog.LevelInfo, "control connection closed", "user", caller.UserID, "error", err)
			}
			return
		}
		select {
		case slots <- struct{}{}:
		case <-ctx.Done():
			return
		}
		requests.Go(func() {
			defer func() { <-slots }()
			response := refused
			if response == nil {
				response = s.handler.Handle(ctx, caller, payload)
			}
			writeCtx, stopWrite := context.WithTimeout(ctx, 5*time.Second)
			defer stopWrite()
			if err := writes.Lock(writeCtx); err != nil {
				cancel()
				return
			}
			defer writes.Unlock()
			deadline, _ := writeCtx.Deadline()
			if err := conn.SetWriteDeadline(deadline); err != nil {
				cancel()
				return
			}
			if err := frame.Write(conn, frame.KindResponse, response); err != nil {
				cancel()
			}
		})
	}
}

func (s *server) read(conn net.Conn, caller peer.Identity) (payload, refused []byte, err error) {
	length, err := frame.ReadHeader(conn, frame.KindRequest)
	if err != nil {
		return nil, nil, err
	}
	if err = conn.SetReadDeadline(time.Now().Add(30 * time.Second)); err != nil {
		return nil, nil, err
	}
	defer func() {
		if clearErr := conn.SetReadDeadline(time.Time{}); err == nil {
			err = clearErr
		}
	}()
	if s.gate != nil && length > smallRequestBytes {
		if refusal := s.gate.Refusal(caller); refusal != nil {
			head, err := frame.Skip(conn, length, make([]byte, headBytes))
			if err != nil {
				return nil, nil, err
			}
			return nil, refusal(head), nil
		}
	}
	payload, err = frame.ReadPayload(conn, length)
	return payload, nil, err
}
