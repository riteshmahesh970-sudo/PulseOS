#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
: "${ANDROID_HOME:?Set ANDROID_HOME}"
bt="${BUILD_TOOLS:-$ANDROID_HOME/build-tools/35.0.0}"
jar="${ANDROID_JAR:-$ANDROID_HOME/platforms/android-35/android.jar}"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
mkdir -p "$temp/asset" "$temp/res/drawable" "$temp/classes"
cp dist/index.html "$temp/asset/index.html"
cp mark.xml "$temp/res/drawable/"
"$bt/aapt2" compile --dir "$temp/res" -o "$temp/res.zip"
"$bt/aapt2" link -I "$jar" -A "$temp/asset" --manifest AndroidManifest.xml -o "$temp/app.apk" "$temp/res.zip"
if [ -n "${ECJ_JAR:-}" ]; then
  java -jar "$ECJ_JAR" -encoding UTF-8 -proc:none -source 1.8 -target 1.8 -bootclasspath "$jar:$bt/core-lambda-stubs.jar" -d "$temp/classes" MainActivity.java
else
  javac -encoding UTF-8 --release 11 -classpath "$jar" -d "$temp/classes" MainActivity.java
fi
"$bt/d8" --min-api 28 --release --lib "$jar" --output "$temp" "$temp"/classes/dev/pulseos/lab/*.class
(cd "$temp" && zip -q app.apk classes.dex)
"$bt/zipalign" -f 4 "$temp/app.apk" "$temp/aligned.apk"
if [ -z "${PULSE_KEYSTORE:-}" ]; then
  export PULSE_KEYSTORE="$temp/debug.p12"
  PULSE_PASSWORD=$(python3 -c 'import secrets; print(secrets.token_hex(24))')
  export PULSE_PASSWORD
  keytool -genkeypair -keystore "$PULSE_KEYSTORE" -storetype PKCS12 -storepass:env PULSE_PASSWORD -alias preview -dname "CN=PulseOS Preview" -keyalg RSA -keysize 3072 -validity 800 >/dev/null
fi
apk=dist/PulseOS.apk
"$bt/apksigner" sign --ks "$PULSE_KEYSTORE" --ks-pass env:PULSE_PASSWORD --out "$apk" "$temp/aligned.apk"
"$bt/apksigner" verify --verbose "$apk"
"$bt/zipalign" -c 4 "$apk"
unzip -p "$apk" assets/index.html | cmp - dist/index.html
echo 'Android payload verified.'
