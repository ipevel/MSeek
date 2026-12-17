#!/bin/bash
set -euo pipefail
package=$1
go_licenses=${GO_LICENSES:-go-licenses}
ignore=(--ignore github.com/ipevel/MSeek/core/ --ignore github.com/openweir/subconv)
listed=" "
bare=()
failed=0
fail() { echo "::error::$1"; failed=1; }

deps=$(go list -deps -f '{{.ImportPath}} {{with .Module}}{{.Path}}{{end}}' "$package" | tr -d '\r')

while read -r module file licence; do
  [[ -z ${module:-} || $module == \#* ]] && continue
  listed+="$module "
  ignore+=(--ignore "$module/")
  if grep -qxF "$module $module" <<< "$deps"; then ignore+=(--ignore "$module"); bare+=("$module"); fi
  if ! go mod download "$module" 2>/dev/null; then
    fail "core/go-licenses-notices.txt lists $module, which go.mod no longer requires"; continue
  fi
  dir=$(go list -m -f '{{.Dir}}' "$module" | tr -d '\r')
  if [[ ! -f $dir/$file ]]; then fail "$module has no $file"; continue; fi
  text=$(tr -s ' \t\r\n' ' ' < "$dir/$file")
  case $licence in
    GPL-3.0-or-later) phrase="either version 3 of the License, or (at your option) any later version" ;;
    MIT) phrase="Permission is hereby granted, free of charge" ;;
    *) fail "$module: the gate has no check for $licence"; continue ;;
  esac
  [[ $text == *"$phrase"* ]] || fail "$module's $file no longer states $licence"
done < <(tr -d '\r' < go-licenses-notices.txt)

while read -r module; do
  [[ $listed == *" $module "* ]] && continue
  for entry in ${bare[@]+"${bare[@]}"}; do
    if [[ $module == "$entry"* ]]; then
      fail "$module starts with the listed $entry, so go-licenses would skip it: check its licence and list it"
    fi
  done
done < <(awk 'NF > 1 { print $2 }' <<< "$deps" | sort -u)

"$go_licenses" check "$package" "${ignore[@]}" --disallowed_types forbidden,unknown || failed=1
exit "$failed"
