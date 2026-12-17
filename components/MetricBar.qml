import QtQuick
import qs.Commons
import qs.Commons as Commons

Item {
  id: root
  property real value: 0 // 0..100
  property color fillColor: Commons.Color.accent
  property color trackColor: Util.alpha(Commons.Color.popups.text, 0.14)
  property int barHeight: Style.space(6)

  implicitHeight: barHeight
  implicitWidth: Style.space(80)

  Rectangle {
    anchors.fill: parent
    radius: Math.min(3, height / 2)
    color: root.trackColor
    clip: true

    Rectangle {
      height: parent.height
      width: Math.max(0, Math.min(parent.width, parent.width * (Math.max(0, Math.min(100, root.value)) / 100)))
      radius: parent.radius
      color: root.fillColor

      Behavior on width {
        NumberAnimation {
          duration: Style.duration(180)
          easing.type: Easing.OutCubic
        }
      }
    }
  }
}
