//go:build (windows || linux) && with_naive && with_purego

package main

import (
	"path/filepath"
	"runtime"

	cronet "github.com/openweir/cronet-go"
)

func loadNativeRuntime(directory string) error {
	return cronet.LoadLibrary(filepath.Join(directory, nativeLibrary()))
}

func nativeLibrary() string {
	if runtime.GOOS == "windows" {
		return "libcronet.dll"
	}
	return "libcronet.so"
}
