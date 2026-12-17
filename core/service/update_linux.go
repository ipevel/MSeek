package main

import (
	"bufio"
	"bytes"
	"crypto/ed25519"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"strconv"
	"strings"
	"syscall"

	"github.com/ipevel/MSeek/core/internal/product"
)

const (
	exitRefused       = 3
	exitInstallFailed = 4
)

const (
	packageName       = "mseek"
	packageFormatName = "package-format"
	updateCache       = "/var/cache/mseek"
	sumsName          = "SHA256SUMS"
	maxPackageBytes   = 1 << 30
	maxSumsBytes      = 64 << 10
)

const (
	dpkgDeb = "/usr/bin/dpkg-deb"
	rpmTool = "/usr/bin/rpm"
	aptGet  = "/usr/bin/apt-get"
	dnf     = "/usr/bin/dnf"
	zypper  = "/usr/bin/zypper"
)

const toolPath = "PATH=/usr/sbin:/usr/bin:/sbin:/bin"

var releaseVersion = regexp.MustCompile(`^(\d+)\.(\d+)\.(\d+)$`)

var debianRevision = regexp.MustCompile(`-\d+$`)

var sumsLine = regexp.MustCompile(`^([0-9a-fA-F]{64}) [ *](.+)$`)

func installUpdate(pkg, sums, signature string) error {
	if err := requireRoot("-install-update", os.Geteuid()); err != nil {
		return err
	}
	if err := ranByPkexec("-install-update", os.Getenv("PKEXEC_UID")); err != nil {
		return err
	}
	executable, err := os.Executable()
	if err != nil {
		return err
	}
	format, err := packageFormat(filepath.Join(filepath.Dir(executable), packageFormatName))
	if err != nil {
		return err
	}
	return update{
		key:       product.LinuxUpdateKey,
		installed: product.Version,
		arch:      runtime.GOARCH,
		format:    format,
		cache:     updateCache,
		owner:     0,
		tools:     systemTools(),
	}.install(pkg, sums, signature)
}

type update struct {
	key       string
	installed string
	arch      string
	format    string
	cache     string
	owner     int
	tools     packageTools
}

type packageTools struct {
	output func(name string, args ...string) ([]byte, error)
	run    func(dir, name string, args ...string) error
	exists func(path string) bool
}

type copied struct {
	source, copy string
	limit        int64
}

func (u update) install(pkg, sums, signature string) error {
	key, err := updateKey(u.key)
	if err != nil {
		return refused(err)
	}
	name := filepath.Base(pkg)
	version, err := u.assetVersion(name)
	if err != nil {
		return refused(err)
	}
	for _, path := range []string{pkg, sums, signature} {
		if !filepath.IsAbs(path) {
			return refused(fmt.Errorf("%q is not an absolute path", path))
		}
	}
	command, err := installCommand(u.format, name, u.tools.exists)
	if err != nil {
		return err
	}
	dir, err := workDir(u.cache, u.owner)
	if err != nil {
		return err
	}
	defer func() {
		if err := os.RemoveAll(dir); err != nil {
			fmt.Fprintln(os.Stderr, "remove the update's copies:", err)
		}
	}()
	files := []copied{
		{source: pkg, copy: filepath.Join(dir, name), limit: maxPackageBytes},
		{source: sums, copy: filepath.Join(dir, sumsName), limit: maxSumsBytes},
		{source: signature, copy: filepath.Join(dir, sumsName+".sig"), limit: ed25519.SignatureSize},
	}
	for _, file := range files {
		if err := copyIn(file.source, file.copy, file.limit); err != nil {
			return refused(err)
		}
	}
	pkgCopy, sumsCopy, signatureCopy := files[0].copy, files[1].copy, files[2].copy
	if err := checkSums(key, sumsCopy, signatureCopy); err != nil {
		return refused(err)
	}
	if err := checkListed(sumsCopy, name, pkgCopy); err != nil {
		return refused(err)
	}
	info, err := u.tools.inspect(u.format, pkgCopy)
	if err != nil {
		return refused(err)
	}
	if err := u.check(info, version); err != nil {
		return refused(err)
	}
	if err := u.tools.run(dir, command[0], command[1:]...); err != nil {
		return &exitError{code: exitInstallFailed, err: fmt.Errorf("-install-update: %s: %w", filepath.Base(command[0]), err)}
	}
	return nil
}

func refused(err error) error {
	return &exitError{code: exitRefused, err: fmt.Errorf("-install-update: %w", err)}
}

func packageFormat(path string) (string, error) {
	data, err := os.ReadFile(path)
	if err != nil {
		return "", fmt.Errorf("-install-update: the package format: %w", err)
	}
	format := strings.TrimSpace(string(data))
	if format != "deb" && format != "rpm" {
		return "", fmt.Errorf("-install-update: %s says %q, not deb or rpm", path, format)
	}
	return format, nil
}

func updateKey(text string) (ed25519.PublicKey, error) {
	if text == "" {
		return nil, errors.New("this build has no update key (MSEEK_LINUX_UPDATE_KEY)")
	}
	raw, err := base64.StdEncoding.Strict().DecodeString(text)
	if err != nil || len(raw) != ed25519.PublicKeySize {
		return nil, fmt.Errorf("the update key is not an Ed25519 public key's %d bytes in base64", ed25519.PublicKeySize)
	}
	return ed25519.PublicKey(raw), nil
}

func machine(goarch string) string {
	if goarch == "amd64" {
		return "x64"
	}
	return goarch
}

func (u update) assetVersion(name string) (string, error) {
	prefix := product.DisplayName + "-"
	suffix := "-linux-" + machine(u.arch) + "." + u.format
	version, ok := strings.CutPrefix(name, prefix)
	if ok {
		version, ok = strings.CutSuffix(version, suffix)
	}
	if !ok || !releaseVersion.MatchString(version) {
		return "", fmt.Errorf("%q is not a release's package for this machine (%s<version>%s)", name, prefix, suffix)
	}
	return version, nil
}

func installCommand(format, name string, exists func(string) bool) ([]string, error) {
	file := "./" + name
	switch {
	case format == "deb" && exists(aptGet):
		return []string{aptGet, "install", "-y",
			"-o", "Dpkg::Options::=--force-confdef", "-o", "Dpkg::Options::=--force-confold",
			"-o", "DPkg::Lock::Timeout=60",
			file}, nil
	case format == "rpm" && exists(dnf):
		return []string{dnf, "-y", "install", file}, nil
	case format == "rpm" && exists(zypper):
		return []string{zypper, "-n", "install", "--allow-unsigned-rpm", file}, nil
	case format == "deb":
		return nil, fmt.Errorf("-install-update: %s is not installed", aptGet)
	case format == "rpm":
		return nil, fmt.Errorf("-install-update: neither %s nor %s is installed", dnf, zypper)
	}
	return nil, fmt.Errorf("-install-update: no package manager for %q", format)
}

func workDir(cache string, owner int) (string, error) {
	if err := os.Mkdir(cache, 0o755); err != nil && !errors.Is(err, fs.ErrExist) {
		return "", err
	}
	info, err := os.Lstat(cache)
	if err != nil {
		return "", err
	}
	stat, ok := info.Sys().(*syscall.Stat_t)
	switch {
	case !info.IsDir():
		return "", fmt.Errorf("-install-update: %s is not a directory", cache)
	case !ok || int(stat.Uid) != owner:
		return "", fmt.Errorf("-install-update: %s does not belong to uid %d", cache, owner)
	case info.Mode().Perm()&0o022 != 0:
		return "", fmt.Errorf("-install-update: others than its owner may write to %s", cache)
	}
	return os.MkdirTemp(cache, "update-")
}

func copyIn(source, target string, limit int64) error {
	in, err := os.OpenFile(source, os.O_RDONLY|syscall.O_NOFOLLOW|syscall.O_NONBLOCK, 0)
	if errors.Is(err, syscall.ELOOP) {
		return fmt.Errorf("%s is a symbolic link", source)
	}
	if err != nil {
		return err
	}
	defer in.Close()
	info, err := in.Stat()
	if err != nil {
		return err
	}
	if !info.Mode().IsRegular() {
		return fmt.Errorf("%s is not a regular file", source)
	}
	if info.Size() > limit {
		return fmt.Errorf("%s has more than %d bytes", source, limit)
	}
	out, err := os.OpenFile(target, os.O_WRONLY|os.O_CREATE|os.O_EXCL|syscall.O_NOFOLLOW, 0o600)
	if err != nil {
		return err
	}
	n, err := io.Copy(out, io.LimitReader(in, limit+1))
	if closeErr := out.Close(); err == nil {
		err = closeErr
	}
	if err != nil {
		return fmt.Errorf("copy %s: %w", source, err)
	}
	if n > limit {
		return fmt.Errorf("%s has more than %d bytes", source, limit)
	}
	return nil
}

func checkSums(key ed25519.PublicKey, sums, signature string) error {
	body, err := os.ReadFile(sums)
	if err != nil {
		return err
	}
	sig, err := os.ReadFile(signature)
	if err != nil {
		return err
	}
	if len(sig) != ed25519.SignatureSize {
		return fmt.Errorf("%s.sig has %d bytes, not an Ed25519 signature's %d", sumsName, len(sig), ed25519.SignatureSize)
	}
	if !ed25519.Verify(key, body, sig) {
		return fmt.Errorf("%s.sig is not the update key's signature of %s", sumsName, sumsName)
	}
	return nil
}

func checkListed(sums, name, path string) error {
	body, err := os.ReadFile(sums)
	if err != nil {
		return err
	}
	want := ""
	lines := bufio.NewScanner(bytes.NewReader(body))
	for lines.Scan() {
		match := sumsLine.FindStringSubmatch(strings.TrimSpace(lines.Text()))
		if match != nil && strings.TrimSpace(match[2]) == name {
			want = strings.ToLower(match[1])
		}
	}
	if err := lines.Err(); err != nil {
		return err
	}
	if want == "" {
		return fmt.Errorf("%s does not list %s", sumsName, name)
	}
	file, err := os.Open(path)
	if err != nil {
		return err
	}
	defer file.Close()
	digest := sha256.New()
	if _, err := io.Copy(digest, file); err != nil {
		return err
	}
	if got := hex.EncodeToString(digest.Sum(nil)); got != want {
		return fmt.Errorf("%s has SHA-256 %s, not the %s that %s lists", name, got, want, sumsName)
	}
	return nil
}

type packageInfo struct {
	name, version, arch string
}

func (t packageTools) inspect(format, path string) (packageInfo, error) {
	switch format {
	case "deb":
		out, err := t.output(dpkgDeb, "-f", path, "Package", "Version", "Architecture")
		if err != nil {
			return packageInfo{}, fmt.Errorf("dpkg-deb: %w", err)
		}
		fields := controlFields(out)
		return packageInfo{name: fields["Package"], version: fields["Version"], arch: fields["Architecture"]}, nil
	case "rpm":
		out, err := t.output(rpmTool, "-qp", "--qf", `%{NAME}\n%{VERSION}\n%{ARCH}\n`, path)
		if err != nil {
			return packageInfo{}, fmt.Errorf("rpm: %w", err)
		}
		lines := strings.Split(strings.TrimSuffix(string(out), "\n"), "\n")
		if len(lines) != 3 {
			return packageInfo{}, fmt.Errorf("rpm answered %q", out)
		}
		return packageInfo{name: lines[0], version: lines[1], arch: lines[2]}, nil
	}
	return packageInfo{}, fmt.Errorf("no tool reads a %q package", format)
}

func controlFields(out []byte) map[string]string {
	fields := map[string]string{}
	for line := range strings.SplitSeq(string(out), "\n") {
		if name, value, ok := strings.Cut(line, ":"); ok {
			fields[strings.TrimSpace(name)] = strings.TrimSpace(value)
		}
	}
	return fields
}

var packageArch = map[string]map[string]string{
	"deb": {"amd64": "amd64", "arm64": "arm64"},
	"rpm": {"amd64": "x86_64", "arm64": "aarch64"},
}

func (u update) check(info packageInfo, assetVersion string) error {
	if info.name != packageName {
		return fmt.Errorf("the package is %q, not %s", info.name, packageName)
	}
	if want := packageArch[u.format][u.arch]; info.arch != want {
		return fmt.Errorf("the package is for %q, not %s", info.arch, want)
	}
	version := info.version
	if u.format == "deb" {
		version = debianRevision.ReplaceAllString(version, "")
	}
	if version != assetVersion {
		return fmt.Errorf("the package is version %q, not the %s its name says", info.version, assetVersion)
	}
	newer, err := isNewer(version, u.installed)
	if err != nil {
		return err
	}
	if !newer {
		return fmt.Errorf("%s is not newer than the installed %s", version, u.installed)
	}
	return nil
}

func isNewer(version, than string) (bool, error) {
	next, ok := parseVersion(version)
	if !ok {
		return false, fmt.Errorf("%q is not a release version", version)
	}
	current, ok := parseVersion(than)
	if !ok {
		return false, fmt.Errorf("the installed version %q is not a release version", than)
	}
	for i := range next {
		if next[i] != current[i] {
			return next[i] > current[i], nil
		}
	}
	return false, nil
}

func parseVersion(text string) ([3]int, bool) {
	var parts [3]int
	match := releaseVersion.FindStringSubmatch(text)
	if match == nil {
		return parts, false
	}
	for i := range parts {
		n, err := strconv.Atoi(match[i+1])
		if err != nil {
			return parts, false
		}
		parts[i] = n
	}
	return parts, true
}

func systemTools() packageTools {
	environment := append(os.Environ(), toolPath, "LC_ALL=C", "DEBIAN_FRONTEND=noninteractive")
	return packageTools{
		output: func(name string, args ...string) ([]byte, error) {
			command := exec.Command(name, args...)
			command.Env = environment
			command.Stderr = os.Stderr
			return command.Output()
		},
		run: func(dir, name string, args ...string) error {
			command := exec.Command(name, args...)
			command.Dir = dir
			command.Env = environment
			command.Stdout, command.Stderr = os.Stdout, os.Stderr
			return command.Run()
		},
		exists: func(path string) bool {
			info, err := os.Stat(path)
			return err == nil && info.Mode().IsRegular()
		},
	}
}
