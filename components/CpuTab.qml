import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import "Format.js" as Fmt

ColumnLayout {
  id: root
  property var cpu: ({})
  property var history: []
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    PlainText {
      text: root.strings ? root.strings.t("tab.cpu") : "CPU"
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
    Item { Layout.fillWidth: true }
    PlainText {
      text: Commons.I18n.formatNumber(Number(root.cpu.total_pct || 0), 1) + "%"
      color: Number(root.cpu.total_pct || 0) >= 85 ? Commons.Color.urgent : Commons.Color.accent
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
  }

  Sparkline {
    Layout.fillWidth: true
    values: root.history
    maxValue: 100
  }

  // Breakdown strip: User / System / IOWait / Load
  RowLayout {
    Layout.fillWidth: true
    spacing: Style.space(8)

    PlainText {
      text: (root.strings ? root.strings.t("cpu.user") : "User") + " " + Commons.I18n.formatNumber(Number(root.cpu.user_pct || 0), 1) + "%"
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
    PlainText {
      text: (root.strings ? root.strings.t("cpu.system") : "Sys") + " " + Commons.I18n.formatNumber(Number(root.cpu.system_pct || 0), 1) + "%"
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
    Item { Layout.fillWidth: true }
    PlainText {
      text: "Load " + Number(root.cpu.load_1 || 0).toFixed(2) + " " + Number(root.cpu.load_5 || 0).toFixed(2)
      color: root.muted
      font.pixelSize: Style.font.bodySmall
    }
  }

  // E-Cores / P-Cores cluster cards
  PlainText {
    text: root.strings ? root.strings.t("cpu.clusters") : "Apple Silicon Clusters"
    color: root.muted
    font.pixelSize: Style.font.bodySmall
    font.bold: true
  }

  RowLayout {
    Layout.fillWidth: true
    spacing: Style.space(6)

    Repeater {
      model: root.cpu.clusters || []
      delegate: Rectangle {
        required property var modelData
        Layout.fillWidth: true
        implicitHeight: clusterCol.implicitHeight + Style.space(12)
        radius: Math.min(6, Style.cornerRadius)
        color: root.panelBg

        ColumnLayout {
          id: clusterCol
          anchors.fill: parent
          anchors.margins: Style.space(6)
          spacing: Style.space(4)

          RowLayout {
            Layout.fillWidth: true
            PlainText {
              text: String(modelData.name || "Cluster") + " (" + Number(modelData.core_count || 0) + ")"
              font.bold: true
              font.pixelSize: Style.font.bodySmall
            }
            Item { Layout.fillWidth: true }
            PlainText {
              text: Commons.I18n.formatNumber(Number(modelData.usage_pct || 0), 0) + "%"
              color: modelData.kind === "P" ? Commons.Color.accent : Commons.Color.popups.text
              font.bold: true
              font.pixelSize: Style.font.bodySmall
            }
          }

          MetricBar {
            Layout.fillWidth: true
            value: Number(modelData.usage_pct || 0)
            fillColor: modelData.kind === "P" ? Commons.Color.accent : Util.alpha(Commons.Color.accent, 0.72)
          }

          RowLayout {
            Layout.fillWidth: true
            PlainText {
              text: Fmt.formatFreq(modelData.freq_mhz)
              color: root.muted
              font.pixelSize: Style.font.bodySmall
            }
            Item { Layout.fillWidth: true }
            PlainText {
              text: String(modelData.governor || "")
              color: root.muted
              font.pixelSize: Style.font.bodySmall
            }
          }
        }
      }
    }
  }

  // Per-core mini bar chart
  RowLayout {
    Layout.fillWidth: true
    spacing: Style.space(4)

    Repeater {
      model: root.cpu.cores || []
      delegate: ColumnLayout {
        required property var modelData
        Layout.fillWidth: true
        spacing: Style.space(2)

        Rectangle {
          Layout.fillWidth: true
          implicitHeight: Style.space(28)
          radius: 2
          color: Util.alpha(Commons.Color.popups.text, 0.1)
          clip: true

          Rectangle {
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            height: Math.max(2, parent.height * (Math.max(0, Math.min(100, Number(modelData.usage_pct || 0))) / 100))
            color: modelData.kind === "P" ? Commons.Color.accent : Util.alpha(Commons.Color.accent, 0.65)
          }
        }

        PlainText {
          Layout.alignment: Qt.AlignHCenter
          text: String(modelData.kind || "C") + String(modelData.id)
          color: root.muted
          font.pixelSize: Style.font.caption
        }
      }
    }
  }

  // Top CPU processes
  PlainText {
    text: root.strings ? root.strings.t("cpu.processes") : "Top CPU Processes"
    color: root.muted
    font.pixelSize: Style.font.bodySmall
    font.bold: true
    visible: (root.cpu.top_processes || []).length > 0
  }

  ColumnLayout {
    Layout.fillWidth: true
    spacing: Style.space(3)
    Repeater {
      model: (root.cpu.top_processes || []).slice(0, 5)
      delegate: RowLayout {
        required property var modelData
        Layout.fillWidth: true
        PlainText {
          Layout.fillWidth: true
          text: String(modelData.name || "")
          font.pixelSize: Style.font.bodySmall
        }
        PlainText {
          text: Commons.I18n.formatNumber(Number(modelData.cpu_pct || 0), 1) + "%"
          color: Commons.Color.accent
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }
}
