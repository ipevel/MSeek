//go:build windows

package sysproxy

import (
	"os"
	"testing"
)

func TestWriteAndRestore(t *testing.T) {
	if os.Getenv("GITHUB_ACTIONS") != "true" {
		t.Skip("changes the system proxy; runs on CI only")
	}
	before, err := read()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		if err := write(before); err != nil {
			t.Errorf("restore %+v: %v", before, err)
		}
		if after, err := read(); err != nil || after != before {
			t.Errorf("after restoring: %+v, %v; want %+v", after, err, before)
		}
	})
	ours := Core(7735)
	if err := write(ours); err != nil {
		t.Fatal(err)
	}
	got, err := read()
	if err != nil {
		t.Fatal(err)
	}
	if got.Flags&Proxy == 0 || got.Server != "127.0.0.1:7735" || got.Bypass != Bypass {
		t.Fatalf("read %+v after writing %+v", got, ours)
	}
}
