//go:build (windows || linux) && with_naive && with_purego

package main

import (
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	cronet "github.com/openweir/cronet-go"
)

func TestNaiveRuntimePinnedToInstallDirectory(t *testing.T) {
	const probe = "MSEEK_TEST_NAIVE_LOADER"
	if os.Getenv(probe) != "1" {
		command := exec.Command(os.Args[0], "-test.run=^TestNaiveRuntimePinnedToInstallDirectory$")
		command.Env = append(os.Environ(), probe+"=1")
		if output, err := command.CombinedOutput(); err != nil {
			t.Fatalf("loader probe: %v\n%s", err, output)
		}
		return
	}
	directory := t.TempDir()
	err := loadNativeRuntime(directory)
	if err == nil || !strings.Contains(err.Error(), filepath.Join(directory, nativeLibrary())) {
		t.Fatalf("missing installed library must fail at its absolute path: %v", err)
	}
	if again := cronet.LoadLibrary(""); again != err {
		t.Fatalf("service and Naive must share the same pinned loader: first=%v, next=%v", err, again)
	}
}
