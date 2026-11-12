import QtQuick
import QtTest
import "../qml/component" as UI

TestCase {
    id: testCase
    name: "ValueSlider"
    width: 400
    height: 200
    visible: true
    when: windowShown

    property var requests: []

    Component {
        id: sliderComponent

        UI.ValueSlider {
            id: slider
            width: 300
            from: 0
            to: 100
            stepSize: 5
            value: 20
            property alias spy: spy
            // Like the app's call sites: apply the request live.
            onValueChangeRequested: v => {
                testCase.requests.push(v);
                slider.value = v;
            }
            SignalSpy {
                id: spy
                target: slider
                signalName: "valueChangeRequested"
            }
        }
    }

    function makeSlider(props) {
        testCase.requests = [];
        const s = createTemporaryObject(sliderComponent, testCase, props || {});
        verify(s !== null);
        return s;
    }

    function fieldOf(slider) {
        // The field lives in the slider's tailing loader.
        function walk(item) {
            for (let i = 0; i < item.children.length; i++) {
                const c = item.children[i];
                if (c.hasOwnProperty("dirty") && c.hasOwnProperty("suffix"))
                    return c;
                const r = walk(c);
                if (r)
                    return r;
            }
            return null;
        }
        const f = walk(slider);
        verify(f !== null, "numeric field exists");
        return f;
    }

    function type(field, text) {
        field.forceActiveFocus();
        field.selectAll();
        field.text = "";
        keyClick(Qt.Key_Backspace);
        for (const ch of text)
            keyClick(ch);
    }

    function test_initialText() {
        const s = makeSlider();
        compare(fieldOf(s).text, "20");
    }

    function test_typedCommits() {
        const s = makeSlider();
        const f = fieldOf(s);
        type(f, "37");
        keyClick(Qt.Key_Return);
        compare(testCase.requests.length, 1);
        compare(testCase.requests[0], 37);
        compare(s.value, 37);
        compare(f.text, "37");
    }

    function test_focusLossCommits() {
        const s = makeSlider();
        const f = fieldOf(s);
        type(f, "41");
        s.forceActiveFocus();
        compare(testCase.requests.length, 1);
        compare(testCase.requests[0], 41);
    }

    function test_clampsHigh() {
        const s = makeSlider();
        const f = fieldOf(s);
        type(f, "99999");
        keyClick(Qt.Key_Return);
        compare(testCase.requests[0], 100);
        compare(s.value, 100);
    }

    function test_clampsLow() {
        const s = makeSlider({ from: 10 });
        const f = fieldOf(s);
        type(f, "3");
        keyClick(Qt.Key_Return);
        compare(testCase.requests[0], 10);
    }

    function test_nanReverts() {
        const s = makeSlider();
        const f = fieldOf(s);
        compare(isNaN(s.resolveTyped("abc")), true);
        compare(isNaN(s.resolveTyped("")), true);
        f.forceActiveFocus();
        f.text = "-";
        f.dirty = true;
        s.forceActiveFocus();
        compare(testCase.requests.length, 0);
        compare(f.text, "20");
    }

    function test_integerRounds() {
        const s = makeSlider({ stepSize: 1 });
        compare(s.effectiveDecimals, 0);
        compare(s.resolveTyped("12.6"), 13);
    }

    function test_floatKeepsExact() {
        const s = makeSlider({ to: 1, stepSize: 0.01, value: 0.5 });
        compare(s.effectiveDecimals, 2);
        compare(s.resolveTyped("0.333"), 0.333);
        compare(s.resolveTyped("0,25"), 0.25);
    }

    function test_snapTyped() {
        const s = makeSlider({ snapTyped: true });
        compare(s.resolveTyped("37"), 35);
        compare(s.resolveTyped("38"), 40);
        compare(s.resolveTyped("99999"), 100);
    }

    function test_notSnappedByDefault() {
        const s = makeSlider();
        compare(s.resolveTyped("37"), 37);
    }

    function test_externalChangeUpdatesField() {
        const s = makeSlider();
        const f = fieldOf(s);
        s.value = 60;
        compare(f.text, "60");
    }

    function test_dragUpdatesField() {
        const s = makeSlider();
        const f = fieldOf(s);
        mouseClick(s, s.leftPadding + (s.availableWidth) * 0.75, s.height / 2);
        verify(testCase.requests.length > 0);
        compare(f.text, s.formatNumber(s.value));
        verify(s.value > 60);
    }

    function test_externalChangeWhileEditingKeepsText() {
        const s = makeSlider();
        const f = fieldOf(s);
        type(f, "7");
        s.value = 60;
        compare(f.text, "7");
    }

    function test_escapeReverts() {
        const s = makeSlider();
        const f = fieldOf(s);
        type(f, "77");
        keyClick(Qt.Key_Escape);
        compare(f.text, "20");
        compare(testCase.requests.length, 0);
    }

    function test_notEditableShowsLabel() {
        const s = makeSlider({ editable: false });
        compare(s.tailing === null, false);
        compare(s.__showField, false);
    }
}
