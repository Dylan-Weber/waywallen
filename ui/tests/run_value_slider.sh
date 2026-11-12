#!/bin/sh
# Runs tst_value_slider.qml with qmltestrunner against the stub Qcm.Material in
# stubs/ (the real one is a static plugin inside waywallen-ui). The stub cannot
# declare the lower-case `typescale` type, so the copy under test swaps it for QtObject (likewise MD.Enum.S for 1).
set -e
here=$(cd "$(dirname "$0")" && pwd)
tmp=$(mktemp -d)
trap 'command rm -rf "$tmp"' EXIT
mkdir -p "$tmp/qml/component" "$tmp/tests"
sed -e 's/MD\.typescale/QtObject/' -e 's/MD\.Enum\.S/1/' "$here/../qml/component/ValueSlider.qml" > "$tmp/qml/component/ValueSlider.qml"
cp "$here/tst_value_slider.qml" "$tmp/tests/"
QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen} exec "${QMLTESTRUNNER:-/usr/lib/qt6/bin/qmltestrunner}" -import "$here/stubs" -input "$tmp/tests/tst_value_slider.qml" "$@"
