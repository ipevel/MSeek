package controlpb

//go:generate sh -c "protoc --plugin=protoc-gen-go=$(go tool -n protoc-gen-go) -I ../../../proto --go_out=. --go_opt=module=github.com/ipevel/MSeek/core/internal/controlpb mseek/protocol/control.proto"
