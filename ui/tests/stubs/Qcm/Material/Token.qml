pragma Singleton
import QtQuick

// Minimal stand-in for the parts of Qcm.Material that ValueSlider touches.
QtObject {
    readonly property QtObject typescale: QtObject {
        readonly property QtObject label_medium: QtObject {
            property int size: 12
        }
        readonly property QtObject body_small: QtObject {
            property int size: 12
        }
    }
    readonly property QtObject color: QtObject {
        readonly property color on_surface_variant: "gray"
    }
}
