package main

import (
	"net"
	"strings"
	"testing"
	"time"

	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/frame"
	"github.com/ipevel/MSeek/core/internal/product"
)

func answer(t *testing.T, conn net.Conn, response *controlpb.Response) <-chan *controlpb.Request {
	t.Helper()
	requests := make(chan *controlpb.Request, 1)
	go func() {
		defer close(requests)
		payload, err := frame.Read(conn, frame.KindRequest)
		if err != nil {
			t.Error(err)
			return
		}
		var request controlpb.Request
		if err := proto.Unmarshal(payload, &request); err != nil {
			t.Error(err)
			return
		}
		requests <- &request
		response.ProtocolVersion, response.Id = product.ProtocolVersion, request.GetId()
		raw, err := proto.Marshal(response)
		if err != nil {
			t.Error(err)
			return
		}
		if err := frame.Write(conn, frame.KindResponse, raw); err != nil {
			t.Error(err)
		}
	}()
	return requests
}

func failure(code string) *controlpb.Response {
	return &controlpb.Response{Result: &controlpb.Response_Error{Error: &controlpb.Error{Code: code, Message: "no"}}}
}

func TestRequestTakeOver(t *testing.T) {
	for _, tc := range []struct {
		response *controlpb.Response
		fails    string
	}{
		{response: failure(control.CodeServiceRestarting)},
		{response: &controlpb.Response{Result: &controlpb.Response_Empty{Empty: &controlpb.Empty{}}}},
		{response: failure(control.CodeOwnedByOtherUser), fails: control.CodeOwnedByOtherUser},
		{response: &controlpb.Response{}, fails: "no answer"},
	} {
		client, server := net.Pipe()
		requests := answer(t, server, tc.response)
		err := requestTakeOver(client)
		client.Close()
		server.Close()
		request := <-requests
		if !request.GetClaim().GetTakeOver() || request.GetProtocolVersion() != product.ProtocolVersion {
			t.Fatalf("request = %v", request)
		}
		if tc.fails == "" && err != nil || tc.fails != "" && (err == nil || !strings.Contains(err.Error(), tc.fails)) {
			t.Fatalf("answered %v: %v", tc.response, err)
		}
	}
}

type deadlineProbe struct {
	net.Conn
	deadline time.Time
}

func (c *deadlineProbe) SetDeadline(d time.Time) error {
	c.deadline = d
	return net.ErrClosed
}
func TestTakeOverRequiresDeadline(t *testing.T) {
	c := new(deadlineProbe)
	start := time.Now()
	if err := requestTakeOver(c); err != net.ErrClosed || c.deadline.Sub(start) < 59*time.Second || c.deadline.Sub(start) > 61*time.Second {
		t.Fatalf("deadline %v, error %v", c.deadline, err)
	}
}
