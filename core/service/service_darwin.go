package main

import "flag"

const noMode = "-socket is required: on macOS the service only runs as a development server"

type releaseModes struct{}

func registerModes(*flag.FlagSet) releaseModes { return releaseModes{} }

func (releaseModes) selected(bool, []string) (func() error, error) { return nil, nil }
