import QtQuick

Item {
    id: root
    property QtObject typescale
    property string text
    property int elide
    visible: false
    TextMetrics {
        id: tm
        text: root.text
    }
    width: tm.advanceWidth
}
