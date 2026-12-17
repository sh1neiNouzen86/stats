import QtQuick
import QtQuick.Layouts
import qs.Commons
import qs.Commons as Commons
import "Format.js" as Fmt

ColumnLayout {
  id: root
  property var ram: ({})
  property var history: []
  property var strings: null
  readonly property color muted: Util.alpha(Commons.Color.popups.text, 0.6)
  readonly property color panelBg: Util.alpha(Commons.Color.popups.text, 0.06)
  readonly property var pressure: root.ram.pressure || ({})

  spacing: Style.space(8)

  RowLayout {
    Layout.fillWidth: true
    PlainText {
      text: root.strings ? root.strings.t("tab.ram") : "Memory"
      font.bold: true
      font.pixelSize: Style.font.subtitle
    }
    Item { Layout.fillWidth: true }
    PlainText {
      text: Fmt.formatBytes(root.ram.used_bytes) + " / " + Fmt.formatBytes(root.ram.total_bytes)
            + " (" + Commons.I18n.formatNumber(Number(root.ram.used_pct || 0), 0) + "%)"
      color: Number(root.ram.used_pct || 0) >= 85 ? Commons.Color.urgent : Commons.Color.accent
      font.bold: true
      font.pixelSize: Style.font.body
    }
  }

  Sparkline {
    Layout.fillWidth: true
    values: root.history
    maxValue: 100
  }

  MetricBar {
    Layout.fillWidth: true
    value: Number(root.ram.used_pct || 0)
    fillColor: Number(root.ram.used_pct || 0) >= 85 ? Commons.Color.urgent : Commons.Color.accent
  }

  GridLayout {
    Layout.fillWidth: true
    columns: 2
    columnSpacing: Style.space(8)
    rowSpacing: Style.space(4)

    Repeater {
      model: [
        { k: root.strings ? root.strings.t("ram.available") : "Available", v: Fmt.formatBytes(root.ram.available_bytes) },
        { k: root.strings ? root.strings.t("ram.cached") : "Cached", v: Fmt.formatBytes(root.ram.cached_bytes) },
        { k: root.strings ? root.strings.t("ram.active") : "Active", v: Fmt.formatBytes(root.ram.active_bytes) },
        { k: root.strings ? root.strings.t("ram.swap") : "Swap", v: Fmt.formatBytes(root.ram.swap_used_bytes) + " / " + Fmt.formatBytes(root.ram.swap_total_bytes) }
      ]
      delegate: RowLayout {
        required property var modelData
        Layout.fillWidth: true
        PlainText {
          text: modelData.k
          color: root.muted
          font.pixelSize: Style.font.bodySmall
        }
        Item { Layout.fillWidth: true }
        PlainText {
          text: modelData.v
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }

  // ZRAM + PSI Pressure strip
  Rectangle {
    Layout.fillWidth: true
    implicitHeight: infoRow.implicitHeight + Style.space(10)
    radius: Math.min(6, Style.cornerRadius)
    color: root.panelBg

    RowLayout {
      id: infoRow
      anchors.fill: parent
      anchors.margins: Style.space(5)
      spacing: Style.space(8)

      PlainText {
        text: "PSI: " + String(root.pressure.level || "normal").toUpperCase()
              + " (" + Number(root.pressure.some_avg10 || 0).toFixed(1) + "%)"
        color: root.pressure.level === "critical" ? Commons.Color.urgent
             : root.pressure.level === "warn" ? Commons.Color.accent
             : Commons.Color.popups.text
        font.bold: true
        font.pixelSize: Style.font.bodySmall
      }
      Item { Layout.fillWidth: true }
      PlainText {
        visible: !!root.ram.zram
        text: root.ram.zram
              ? ("ZRAM " + Fmt.formatBytes(root.ram.zram.orig_data_bytes) + " → " + Fmt.formatBytes(root.ram.zram.compr_data_bytes))
              : ""
        color: root.muted
        font.pixelSize: Style.font.bodySmall
      }
    }
  }

  PlainText {
    visible: (root.ram.top_processes || []).length > 0
    text: root.strings ? root.strings.t("ram.processes") : "Top Memory Processes"
    color: root.muted
    font.pixelSize: Style.font.bodySmall
    font.bold: true
  }

  ColumnLayout {
    Layout.fillWidth: true
    spacing: Style.space(3)
    Repeater {
      model: (root.ram.top_processes || []).slice(0, 5)
      delegate: RowLayout {
        required property var modelData
        Layout.fillWidth: true
        PlainText {
          Layout.fillWidth: true
          text: String(modelData.name || "")
          font.pixelSize: Style.font.bodySmall
        }
        PlainText {
          text: Fmt.formatBytes(modelData.mem_bytes)
          color: Commons.Color.accent
          font.pixelSize: Style.font.bodySmall
        }
      }
    }
  }
}
