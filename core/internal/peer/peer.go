package peer

import "net"

type Identity struct {
	UserID        string
	SessionID     uint32
	ProcessID     uint32
	Administrator bool
}

type Verifier func(net.Conn) (net.Conn, Identity, error)
