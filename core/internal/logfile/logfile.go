package logfile

import (
	"os"
	"sync"
)

type File struct {
	path  string
	limit int64

	mu     sync.Mutex
	file   *os.File
	closed bool
	size   int64
}

func Open(path string, limit int64) (*File, error) {
	f := &File{path: path, limit: limit}
	if err := f.open(0); err != nil {
		return nil, err
	}
	info, err := f.file.Stat()
	if err != nil {
		f.file.Close()
		return nil, err
	}
	f.size = info.Size()
	return f, nil
}

func (f *File) open(flags int) error {
	file, err := os.OpenFile(f.path, os.O_CREATE|os.O_APPEND|os.O_WRONLY|flags, 0o600)
	if err != nil {
		return err
	}
	f.file = file
	return nil
}

func (f *File) Write(p []byte) (int, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.closed {
		return 0, os.ErrClosed
	}
	if f.size > 0 && f.size+int64(len(p)) > f.limit {
		f.rotate()
	}
	if f.file == nil {
		if err := f.open(0); err != nil {
			return 0, err
		}
	}
	n, err := f.file.Write(p)
	f.size += int64(n)
	return n, err
}

func (f *File) rotate() {
	f.file.Close()
	f.file = nil
	f.size = 0
	if err := os.Rename(f.path, f.path+".1"); err == nil {
		_ = f.open(0)
	} else if err := f.open(os.O_TRUNC); err != nil {
		_ = f.open(0)
	}
}

func (f *File) Close() error {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.closed = true
	if f.file == nil {
		return nil
	}
	err := f.file.Close()
	f.file = nil
	return err
}
