pragma ComponentBehavior: Bound
import QtQuick
import Qcm.Material as MD

MD.Slider {
    id: root

    property bool showValue: true
    property string valueText: Math.round(value).toString()
    property string valueMaxText: valueText
    property real valueSpacing: 8
    property MD.typescale valueTypescale: MD.Token.typescale.label_medium
    property color valueColor: MD.Token.color.on_surface_variant
    property int valueHorizontalAlignment: Text.AlignRight
    readonly property real valueTextWidth: Math.ceil(Math.max(valueTextMetric.width, valueMaxTextMetric.width)) + 2

    // Replaces the read-only label with a numeric text field. Typed values go
    // through `requestValue`, so they reach `valueChangeRequested` handlers
    // exactly like a drag does.
    property bool editable: true
    // Typed values stay exact unless this is set, then they snap to the step grid.
    property bool snapTyped: false
    // Digits after the point; -1 derives them from `stepSize` (0 for whole steps).
    property int decimals: -1
    // Shown inside the field after the number, e.g. "ms".
    property string valueSuffix: ""
    readonly property int effectiveDecimals: {
        if (decimals >= 0)
            return Math.min(decimals, 6);
        if (stepSize <= Number.EPSILON)
            return 3;
        const s = Number(stepSize.toPrecision(10)).toString();
        const dot = s.indexOf(".");
        return (dot < 0 || s.indexOf("e") >= 0) ? 0 : Math.min(s.length - dot - 1, 6);
    }
    readonly property bool __showField: showValue && editable
    readonly property real __editWidth: Math.ceil(valueEditMetric.width) + 2 * 12 + 8

    function formatNumber(v) {
        return Number(v).toFixed(effectiveDecimals);
    }

    // Number the user typed -> value to request; NaN when it is not a number.
    function resolveTyped(raw) {
        const t = String(raw).trim().replace(",", ".");
        const n = t.length > 0 ? Number(t) : NaN;
        if (!isFinite(n))
            return NaN;
        const lo = Math.min(from, to);
        const hi = Math.max(from, to);
        let v = Math.min(Math.max(n, lo), hi);
        if (effectiveDecimals === 0)
            v = Math.round(v);
        if (snapTyped && stepSize > Number.EPSILON)
            v = from + Math.round((v - from) / stepSize) * stepSize;
        v = Math.min(Math.max(v, lo), hi);
        return Number(v.toFixed(Math.max(effectiveDecimals, 6)));
    }

    tailingSpacing: valueSpacing
    tailing: showValue ? (editable ? valueField : valueLabel) : null

    MD.TextMetrics {
        id: valueTextMetric
        typescale: root.valueTypescale
        text: root.valueText
        elide: Text.ElideNone
    }

    MD.TextMetrics {
        id: valueMaxTextMetric
        typescale: root.valueTypescale
        text: root.valueMaxText
        elide: Text.ElideNone
    }

    MD.TextMetrics {
        id: valueEditMetric
        typescale: root.valueTypescale
        text: {
            const a = root.formatNumber(root.from);
            const b = root.formatNumber(root.to);
            const longest = a.length > b.length ? a : b;
            return longest + (root.valueSuffix.length > 0 ? " " + root.valueSuffix : "");
        }
        elide: Text.ElideNone
    }

    Component {
        id: valueLabel

        MD.Text {
            width: root.valueTextWidth
            horizontalAlignment: root.valueHorizontalAlignment
            typescale: root.valueTypescale
            color: root.valueColor
            text: root.valueText
            wrapMode: Text.NoWrap
            elide: Text.ElideNone
        }
    }

    Component {
        id: valueField

        MD.TextField {
            id: field

            property bool dirty: false

            width: root.__editWidth
            mdState.size: MD.Enum.S
            horizontalAlignment: TextInput.AlignRight
            suffix: root.valueSuffix
            inputMethodHints: Qt.ImhFormattedNumbersOnly
            validator: RegularExpressionValidator {
                regularExpression: root.effectiveDecimals === 0 ? (Math.min(root.from, root.to) < 0 ? /^-?\d*$/ : /^\d*$/) : (Math.min(root.from, root.to) < 0 ? /^-?\d*([.,]\d*)?$/ : /^\d*([.,]\d*)?$/)
            }
            Accessible.name: root.Accessible.name

            function sync() {
                if (!activeFocus) {
                    dirty = false;
                    text = root.formatNumber(root.previewValue);
                }
            }
            function commit() {
                if (!dirty)
                    return;
                dirty = false;
                const v = root.resolveTyped(text);
                if (isNaN(v)) {
                    text = root.formatNumber(root.previewValue);
                    return;
                }
                root.requestValue(v);
                // `value` may be rebound by the handler, so read it after it ran.
                Qt.callLater(() => {
                    if (!field.activeFocus)
                        field.text = root.formatNumber(root.previewValue);
                });
                text = root.formatNumber(v);
            }
            function revert() {
                dirty = false;
                text = root.formatNumber(root.previewValue);
            }

            Component.onCompleted: text = root.formatNumber(root.previewValue)
            onTextEdited: dirty = true
            onAccepted: commit()
            onEditingFinished: commit()
            onActiveFocusChanged: {
                if (!activeFocus) {
                    commit();
                    sync();
                }
            }
            Keys.onEscapePressed: event => {
                revert();
                root.forceActiveFocus();
                event.accepted = true;
            }

            Connections {
                target: root
                function onPreviewValueChanged() {
                    field.sync();
                }
                function onEffectiveDecimalsChanged() {
                    field.sync();
                }
                function onFromChanged() {
                    field.sync();
                }
                function onToChanged() {
                    field.sync();
                }
            }
        }
    }
}
