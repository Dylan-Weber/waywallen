import QtQuick
import QtQuick.Controls as QQC

// Like Qcm.Material's Slider: setting `value` never signals, `requestValue`
// clamps and emits valueChangeRequested, a drag requests the new value.
QQC.Slider {
    id: control
    property Component tailing: null
    property real tailingSpacing: 8
    readonly property real previewValue: value
    signal valueChangeRequested(real value)
    rightPadding: tailingLoader.item ? tailingLoader.item.width + tailingSpacing : 0

    function requestValue(v) {
        v = Math.min(Math.max(v, Math.min(from, to)), Math.max(from, to));
        if (Math.abs(v - value) < 1e-9)
            return;
        valueChangeRequested(v);
    }
    onMoved: valueChangeRequested(value)

    Loader {
        id: tailingLoader
        sourceComponent: control.tailing
        x: control.width - width
    }
}
