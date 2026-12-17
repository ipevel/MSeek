package main

/*
#include <stdbool.h>
#include <stdlib.h>
*/
import "C"

import (
	"path/filepath"
	"sync"
	"unsafe"

	"github.com/ipevel/MSeek/core/internal/control"
	"github.com/ipevel/MSeek/core/internal/crashlog"
	"github.com/ipevel/MSeek/core/internal/frame"
)

var crashOnce sync.Once

//export mseek_crash_logs
func mseek_crash_logs(home *C.char) {
	crashOnce.Do(func() { _, _ = crashlog.Open(filepath.Join(C.GoString(home), "crashes")) })
}

//export mseek_tunnel_network
func mseek_tunnel_network(length *C.size_t) unsafe.Pointer {
	data := networkJSON()
	*length = C.size_t(len(data))
	return C.CBytes(data)
}

//export mseek_attach_tun
func mseek_attach_tun(fd C.int, home *C.char, resources *C.char, include_all_networks C.bool) *C.char {
	if err := attach(int(fd), C.GoString(home), bool(include_all_networks)); err != nil {
		return C.CString(err.Error())
	}
	return nil
}

//export mseek_detach_tun
func mseek_detach_tun() {
	detach()
}

//export mseek_handle_message
func mseek_handle_message(request unsafe.Pointer, requestLength C.size_t, responseLength *C.size_t) unsafe.Pointer {
	var response []byte
	if requestLength > frame.MaxRequestBytes {
		response = control.EncodeFailure(0, control.CodeInvalidRequest, "request exceeds the size limit")
	} else {
		response = handle(C.GoBytes(request, C.int(requestLength)))
	}
	*responseLength = C.size_t(len(response))
	return C.CBytes(response)
}

//export mseek_free
func mseek_free(buffer unsafe.Pointer) {
	C.free(buffer)
}

func main() {}
