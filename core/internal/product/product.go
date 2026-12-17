package product

const (
	PipeSDDL = "D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)"

	ProtocolVersion = 1
)

var FrameMagic = [4]byte{'M', 'S', 'K', 0}

var Version = "dev"

var SignedRelease = "false"
