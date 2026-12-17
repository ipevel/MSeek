package compose

import (
	"bytes"
	"encoding/json"
	"flag"
	"os"
	"testing"

	"google.golang.org/protobuf/encoding/protojson"
	"google.golang.org/protobuf/proto"

	"github.com/ipevel/MSeek/core/internal/controlpb"
)

var update = flag.Bool("update", false, "rewrite the answers in testdata/core-vectors.json")

const vectorsPath = "../../testdata/core-vectors.json"

type coreVectors struct {
	Comment string          `json:"comment"`
	Compose []composeVector `json:"compose"`
	Inspect []inspectVector `json:"inspect"`
}

type composeVector struct {
	Name        string          `json:"name"`
	Composition json.RawMessage `json:"composition"`
	Report      json.RawMessage `json:"report,omitempty"`
	Error       string          `json:"error,omitempty"`
}

type inspectVector struct {
	Name       string          `json:"name"`
	YAML       string          `json:"yaml"`
	InfoFilter string          `json:"info_filter"`
	Inspection json.RawMessage `json:"inspection,omitempty"`
	Error      string          `json:"error,omitempty"`
}

func TestVectors(t *testing.T) {
	raw, err := os.ReadFile(vectorsPath)
	if err != nil {
		t.Fatal(err)
	}
	var vectors coreVectors
	if err := json.Unmarshal(raw, &vectors); err != nil {
		t.Fatal(err)
	}
	for i := range vectors.Compose {
		v := &vectors.Compose[i]
		composed, err := Compose(vectorComposition(t, v.Composition))
		var report proto.Message
		if err == nil {
			report = composed.Report
		}
		check(t, v.Name, report, err, &v.Report, &v.Error, &controlpb.CompositionReport{})
	}
	for i := range vectors.Inspect {
		v := &vectors.Inspect[i]
		inspection, err := Inspect([]byte(v.YAML), v.InfoFilter, nil)
		if inspection != nil {
			inspection.RoutingJson = nil
		}
		check(t, v.Name, inspection, err, &v.Inspection, &v.Error, &controlpb.InspectSourceResponse{})
	}
	if *update {
		writeVectors(t, &vectors)
	}
}

func vectorComposition(t *testing.T, raw json.RawMessage) Composition {
	t.Helper()
	var message controlpb.Composition
	if err := protojson.Unmarshal(raw, &message); err != nil {
		t.Fatal(err)
	}
	composition := Composition{
		InfoFilter: message.GetInfoFilter(),
		Plan:       []byte(message.GetPlanJson()),
		Warp:       message.GetEgress().GetWarp(),
		VpnGate:    message.GetEgress().GetVpnGate(),
		Mesh:       message.GetMesh(),
	}
	for _, source := range message.GetSources() {
		composition.Sources = append(composition.Sources, Source{
			ID:   source.GetId(),
			Name: source.GetName(),
			YAML: []byte(source.GetYaml()),
		})
	}
	return composition
}

func check(t *testing.T, name string, got proto.Message, err error, answer *json.RawMessage, failure *string, want proto.Message) {
	t.Helper()
	if *update {
		*answer, *failure = nil, ""
		if err != nil {
			*failure = err.Error()
			return
		}
		data, err := protojson.MarshalOptions{UseProtoNames: true}.Marshal(got)
		if err != nil {
			t.Fatal(err)
		}
		*answer = data
		return
	}
	switch {
	case err != nil && *failure == "":
		t.Errorf("%s: %v", name, err)
	case err != nil:
		if err.Error() != *failure {
			t.Errorf("%s: error %q, want %q", name, err, *failure)
		}
	case *failure != "":
		t.Errorf("%s: no error, want %q", name, *failure)
	default:
		if err := protojson.Unmarshal(*answer, want); err != nil {
			t.Fatalf("%s: %v", name, err)
		}
		if !proto.Equal(got, want) {
			t.Errorf("%s: the core answers\n%s\nthe vector has\n%s\n(go test ./internal/compose -run TestVectors -update rewrites it)",
				name, protojson.Format(got), protojson.Format(want))
		}
	}
}

func writeVectors(t *testing.T, vectors *coreVectors) {
	t.Helper()
	var out bytes.Buffer
	encoder := json.NewEncoder(&out)
	encoder.SetEscapeHTML(false)
	encoder.SetIndent("", "  ")
	if err := encoder.Encode(vectors); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(vectorsPath, out.Bytes(), 0o644); err != nil {
		t.Fatal(err)
	}
}
