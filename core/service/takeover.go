package main

import (
	"errors"
	"fmt"
	"net"
	"time"

	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/controlpb"
	"github.com/ipevel/MSeek/core/internal/frame"
	"github.com/ipevel/MSeek/core/internal/product"
)

const takeOverWait = time.Minute

func requestTakeOver(conn net.Conn) error {
	if err := conn.SetDeadline(time.Now().Add(takeOverWait)); err != nil {
		return err
	}
	request, err := proto.Marshal(&controlpb.Request{
		ProtocolVersion: product.ProtocolVersion,
		Id:              1,
		Method:          &controlpb.Request_Claim{Claim: &controlpb.ClaimRequest{TakeOver: true}},
	})
	if err != nil {
		return err
	}
	if err := frame.Write(conn, frame.KindRequest, request); err != nil {
		return err
	}
	payload, err := frame.Read(conn, frame.KindResponse)
	if err != nil {
		return err
	}
	var response controlpb.Response
	if err := proto.Unmarshal(payload, &response); err != nil {
		return err
	}
	switch failure := response.GetError(); {
	case response.GetEmpty() != nil:
		return nil
	case failure.GetCode() == control.CodeServiceRestarting:
		return nil
	case failure != nil:
		return fmt.Errorf("%s: %s", failure.GetCode(), failure.GetMessage())
	}
	return errors.New("the service gave no answer to the take-over")
}
