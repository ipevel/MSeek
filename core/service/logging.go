package main

import (
	"io"

	"github.com/sirupsen/logrus"
)

func silenceMihomo() { logrus.SetOutput(io.Discard) }
