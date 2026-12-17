#!/bin/bash
set -uo pipefail
work=$(mktemp -d "${RUNNER_TEMP:-/tmp}/preflight.XXXXXX")
trap 'rm -rf "$work"' EXIT
failed=0
fail() { echo "::error::$1"; failed=$((failed + 1)); }
ok() { echo "ok  $1"; }
current() {
  local end
  end=$(openssl x509 -in "$2" -noout -enddate 2>/dev/null | cut -d= -f2)
  if ! openssl x509 -in "$2" -noout -checkend 0 >/dev/null 2>&1; then fail "$1 ended on $end"; return 1; fi
  openssl x509 -in "$2" -noout -checkend 2592000 >/dev/null 2>&1 || echo "::warning::$1 ends on $end"
}
unbase64() { printf '%s' "$1" | tr -d '\r\n' | base64 -d 2>/dev/null; }
oneline() { printf '%s' "$1" | tr -d '\r\n'; }
ed25519_public() { openssl pkey -in "$1" -pubout -outform DER 2>/dev/null | tail -c 32 | base64; }

secrets=(NSH_UPDATE_SECRET MACOS_CERTIFICATE_P12 MACOS_CERTIFICATE_PASSWORD APP_PROFILE TUNNEL_PROFILE
         ASC_KEY_P8 ASC_KEY_ID ASC_ISSUER_ID AZURE_CLIENT_ID AZURE_CLIENT_SECRET AZURE_TENANT_ID
         LINUX_UPDATE_PRIVATE_KEY ANDROID_KEYSTORE ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_ALIAS ANDROID_KEY_PASSWORD)
variables=(NSH_UPDATE_PUBLIC_KEY DEVELOPER_ID APPLE_TEAM_ID WINDOWS_SIGNER WINDOWS_SIGNER_EKU
           AZURE_SIGNING_METADATA MSEEK_LINUX_UPDATE_KEY)
for v in "${secrets[@]}"; do [[ -n ${!v:-} ]] || fail "Add the repository secret $v"; done
for v in "${variables[@]}"; do [[ -n ${!v:-} ]] || fail "Add the repository variable $v"; done
if (( failed )); then echo "::error::Release preflight failed: nothing was tagged."; exit 1; fi

if unbase64 "$NSH_UPDATE_SECRET" > "$work/nsh.seed" && [[ $(wc -c < "$work/nsh.seed") -eq 32 ]]; then
  { printf '\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20'; cat "$work/nsh.seed"; } |
    openssl pkey -inform DER -out "$work/nsh.pem" 2>/dev/null
  if [[ $(ed25519_public "$work/nsh.pem") == "$(oneline "$NSH_UPDATE_PUBLIC_KEY")" ]]; then ok "update feed key"
  else fail "NSH_UPDATE_SECRET does not match NSH_UPDATE_PUBLIC_KEY"; fi
else
  fail "NSH_UPDATE_SECRET is not the .secret that nsh keygen writes"
fi

p12read() {
  openssl pkcs12 -in "$work/cert.p12" -passin env:MACOS_CERTIFICATE_PASSWORD "$@" 2>/dev/null ||
    openssl pkcs12 -legacy -in "$work/cert.p12" -passin env:MACOS_CERTIFICATE_PASSWORD "$@" 2>/dev/null
}
if unbase64 "$MACOS_CERTIFICATE_P12" > "$work/cert.p12" &&
   p12read -nokeys -clcerts -out "$work/cert.pem" && p12read -nocerts -nodes -out "$work/key.pem" &&
   openssl x509 -in "$work/cert.pem" -outform DER -out "$work/cert.der" 2>/dev/null && [[ -s $work/key.pem ]]; then
  subject=$(openssl x509 -in "$work/cert.pem" -noout -subject -nameopt multiline)
  cn=$(sed -n 's/^ *commonName *= //p' <<< "$subject")
  ou=$(sed -n 's/^ *organizationalUnitName *= //p' <<< "$subject")
  sha1=$(openssl x509 -in "$work/cert.pem" -noout -fingerprint -sha1 | cut -d= -f2 | tr -d : | tr a-f A-F)
  before=$failed
  [[ $cn == "Developer ID Application: "* ]] || fail "MACOS_CERTIFICATE_P12 holds \"$cn\", not a Developer ID Application certificate"
  [[ $ou == "$APPLE_TEAM_ID" ]] || fail "MACOS_CERTIFICATE_P12 is team $ou's, not APPLE_TEAM_ID's"
  [[ $DEVELOPER_ID == "$cn" || $(oneline "$DEVELOPER_ID" | tr a-f A-F) == "$sha1" ]] || fail "DEVELOPER_ID names neither the certificate in MACOS_CERTIFICATE_P12 nor its SHA-1"
  [[ $(openssl x509 -in "$work/cert.pem" -noout -pubkey | openssl sha256) == "$(openssl pkey -in "$work/key.pem" -pubout | openssl sha256)" ]] ||
    fail "MACOS_CERTIFICATE_P12's private key is not its certificate's"
  current "The Developer ID certificate" "$work/cert.pem"
  (( failed == before )) && ok "Developer ID certificate"
else
  fail "MACOS_CERTIFICATE_P12 is not a base64 .p12 holding a certificate and its key that MACOS_CERTIFICATE_PASSWORD opens"
fi

profile() {
  local name=$1
  if ! unbase64 "${!name}" > "$work/$name.der" ||
    ! openssl smime -inform DER -verify -noverify -in "$work/$name.der" -out "$work/$name.plist" 2>/dev/null; then
    fail "$name is not a base64 provisioning profile"
    return
  fi
  if python3 - "$name" "$work/$name.plist" "$APPLE_TEAM_ID.$2" "$work/cert.der" <<'PY'; then ok "$name"; else failed=$((failed + 1)); fi
import datetime, os, plistlib, sys
name, plist, app_id, cert = sys.argv[1:]
p = plistlib.load(open(plist, "rb"))
entitlements = p.get("Entitlements", {})
problems = []
if entitlements.get("com.apple.application-identifier") != app_id:
    problems.append(f"is for {entitlements.get('com.apple.application-identifier') or 'no App ID'}, not {app_id}")
if p.get("ProvisionsAllDevices") is not True:
    problems.append("is not a Developer ID profile")
if "packet-tunnel-provider-systemextension" not in entitlements.get("com.apple.developer.networking.networkextension", []):
    problems.append("does not grant packet-tunnel-provider-systemextension")
end = p.get("ExpirationDate")
if end is not None:
    end = end.replace(tzinfo=datetime.timezone.utc)
    left = end - datetime.datetime.now(datetime.timezone.utc)
    if left.total_seconds() <= 0:
        problems.append(f"expired on {end:%Y-%m-%d}")
    elif left.days < 30:
        print(f"::warning::{name} expires on {end:%Y-%m-%d}")
if os.path.exists(cert):
    if open(cert, "rb").read() not in p.get("DeveloperCertificates", []):
        problems.append("does not include the certificate in MACOS_CERTIFICATE_P12")
for problem in problems:
    print(f"::error::{name} {problem}")
sys.exit(1 if problems else 0)
PY
}
profile APP_PROFILE org.mseek.mac
profile TUNNEL_PROFILE org.mseek.mac.tunnel.systemextension

printf '%s\n' "$ASC_KEY_P8" > "$work/asc.p8"
if ! openssl pkey -in "$work/asc.p8" -noout 2>/dev/null; then
  fail "ASC_KEY_P8 is not the .p8 private key App Store Connect issued"
else
  status=$(python3 - "$work/asc.p8" <<'PY'
import base64, json, os, subprocess, sys, time, urllib.error, urllib.request

def b64url(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=")

def der_integers(der):
    i = 2 if der[1] < 0x80 else 2 + (der[1] & 0x7F)
    values = []
    while i < len(der):
        length = der[i + 1]
        values.append(int.from_bytes(der[i + 2 : i + 2 + length], "big"))
        i += 2 + length
    return values

now = int(time.time())
header = {"alg": "ES256", "kid": os.environ["ASC_KEY_ID"].strip(), "typ": "JWT"}
claims = {"iss": os.environ["ASC_ISSUER_ID"].strip(), "iat": now, "exp": now + 300, "aud": "appstoreconnect-v1"}
signing_input = b64url(json.dumps(header).encode()) + b"." + b64url(json.dumps(claims).encode())
der = subprocess.run(["openssl", "dgst", "-sha256", "-sign", sys.argv[1]], input=signing_input,
                     capture_output=True, check=True).stdout
r, s = der_integers(der)
token = signing_input + b"." + b64url(r.to_bytes(32, "big") + s.to_bytes(32, "big"))
request = urllib.request.Request("https://api.appstoreconnect.apple.com/v1/apps?limit=1",
                                 headers={"Authorization": "Bearer " + token.decode()})
for attempt in range(3):
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            print(response.status)
        break
    except urllib.error.HTTPError as error:
        status = error.code
        if status != 429 and not 500 <= status < 600:
            print(status)
            break
    except OSError:
        status = 0
    if attempt < 2:
        time.sleep(5 * 2**attempt)
else:
    print(status)
PY
)
  case $status in
    200) ok "App Store Connect key" ;;
    403) ok "App Store Connect key (signed in; the key cannot list apps)" ;;
    401) fail "App Store Connect refuses ASC_KEY_P8 with ASC_KEY_ID and ASC_ISSUER_ID: revoked, or the ID or issuer is wrong" ;;
    *) fail "App Store Connect could not be asked about ASC_KEY_P8 (HTTP ${status:-none})" ;;
  esac
fi

status=$(oneline "$AZURE_CLIENT_SECRET" | curl -sS --retry 3 --max-time 60 -o "$work/azure.json" -w '%{http_code}' \
  --data-urlencode "client_id=$(oneline "$AZURE_CLIENT_ID")" --data-urlencode "client_secret@-" \
  --data-urlencode grant_type=client_credentials --data-urlencode "scope=https://codesigning.azure.net/.default" \
  "https://login.microsoftonline.com/$(oneline "$AZURE_TENANT_ID")/oauth2/v2.0/token" 2>/dev/null)
if [[ $status == 200 ]]; then
  ok "Azure credentials"
else
  code=$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1])).get("error_codes", [""])[0])' "$work/azure.json" 2>/dev/null)
  case $code in
    7000222) fail "AZURE_CLIENT_SECRET has expired: add a new client secret to the app registration" ;;
    7000215) fail "AZURE_CLIENT_SECRET is not a secret of the AZURE_CLIENT_ID app registration" ;;
    700016) fail "AZURE_CLIENT_ID is not an app registration in AZURE_TENANT_ID" ;;
    90002 | 900023) fail "AZURE_TENANT_ID is not a tenant" ;;
    *) fail "Azure did not sign in with AZURE_CLIENT_ID and AZURE_CLIENT_SECRET (HTTP ${status:-none}${code:+, AADSTS$code})" ;;
  esac
fi
lacks=$(python3 - <<'PY' 2>/dev/null
import json, os
try:
    metadata = json.loads(os.environ["AZURE_SIGNING_METADATA"])
except ValueError:
    print("is not JSON")
else:
    keys = [k for k in ("Endpoint", "CodeSigningAccountName", "CertificateProfileName")
            if not (isinstance(metadata, dict) and metadata.get(k))]
    if keys:
        print("lacks " + ", ".join(keys))
PY
)
if [[ -z $lacks ]]; then ok "Azure signing metadata"; else fail "AZURE_SIGNING_METADATA $lacks"; fi
if [[ $WINDOWS_SIGNER_EKU =~ ^[0-9]+(\.[0-9]+)+$ ]]; then ok "Windows signer EKU"; else fail "WINDOWS_SIGNER_EKU is not an OID"; fi

printf '%s\n' "$LINUX_UPDATE_PRIVATE_KEY" > "$work/linux.pem"
public=$(ed25519_public "$work/linux.pem")
if [[ -z $public || $(openssl pkey -in "$work/linux.pem" -noout -text 2>/dev/null | head -1) != ED25519* ]]; then
  fail "LINUX_UPDATE_PRIVATE_KEY is not an Ed25519 private key"
elif [[ $public == "$(oneline "$MSEEK_LINUX_UPDATE_KEY")" ]]; then
  ok "Linux update key"
else
  fail "LINUX_UPDATE_PRIVATE_KEY does not match MSEEK_LINUX_UPDATE_KEY"
fi

keytool=${JAVA_HOME:+$JAVA_HOME/bin/}keytool
store=(-keystore "$work/android.keystore" -storepass:env ANDROID_KEYSTORE_PASSWORD)
if ! unbase64 "$ANDROID_KEYSTORE" > "$work/android.keystore"; then
  fail "ANDROID_KEYSTORE is not base64"
elif ! type=$("$keytool" -list "${store[@]}" 2>/dev/null | sed -n 's/^Keystore type: //p') || [[ -z $type ]]; then
  fail "ANDROID_KEYSTORE does not open with ANDROID_KEYSTORE_PASSWORD"
elif ! "$keytool" -list "${store[@]}" -alias "$ANDROID_KEY_ALIAS" >/dev/null 2>&1; then
  fail "ANDROID_KEYSTORE has no key $ANDROID_KEY_ALIAS"
else
  before=$failed
  if [[ $type == PKCS12 ]]; then
    [[ $ANDROID_KEY_PASSWORD == "$ANDROID_KEYSTORE_PASSWORD" ]] ||
      fail "ANDROID_KEY_PASSWORD must be ANDROID_KEYSTORE_PASSWORD: the keystore is PKCS12"
  else
    "$keytool" -certreq "${store[@]}" -alias "$ANDROID_KEY_ALIAS" -keypass:env ANDROID_KEY_PASSWORD \
      -file "$work/android.csr" >/dev/null 2>&1 || fail "ANDROID_KEY_PASSWORD does not unlock the key $ANDROID_KEY_ALIAS"
  fi
  "$keytool" -exportcert -rfc "${store[@]}" -alias "$ANDROID_KEY_ALIAS" -file "$work/android.pem" >/dev/null 2>&1 &&
    current "The Android signing certificate" "$work/android.pem"
  (( failed == before )) && ok "Android keystore"
fi

if (( failed )); then echo "::error::Release preflight failed: nothing was tagged."; exit 1; fi
echo "Release preflight passed."
