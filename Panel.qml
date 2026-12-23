import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import Quickshell
import Quickshell.Io
import qs.Commons
import qs.Commons as Commons
import qs.Ui
import "components" as StatsUi
import "components/Format.js" as Fmt

Panel {
  id: root
  moduleName: "io.github.sh1neinouzen86.stats"
  ipcTarget: ""
  manageIpc: false

  implicitWidth: barRow.implicitWidth
  implicitHeight: barRow.implicitHeight

  readonly property bool vertical: root.bar ? root.bar.vertical : false
  readonly property color foreground: root.barForeground
  readonly property color urgentColor: root.bar ? root.bar.urgent : Commons.Color.urgent
  readonly property color accentColor: Commons.Color.accent
  readonly property string fontFamily: root.bar ? root.bar.fontFamily : Style.font.family

  // Configurable bar modules (mirroring exelban/stats modular menu bar)
  property int intervalMs: Math.max(500, Math.min(10000, Number(setting("intervalMs", 1500)) || 1500))
  property bool showCpu: setting("showCpu", true) !== false
  property bool showGpu: setting("showGpu", true) !== false
  property bool showRam: setting("showRam", true) !== false
  property bool showPower: setting("showPower", true) !== false
  property bool showTemp: setting("showTemp", false) === true
  property bool showNet: setting("showNet", false) === true
  property bool showFan: setting("showFan", false) === true
  property bool showBattery: setting("showBattery", false) === true
  property string configuredProbePath: String(setting("probePath", "") || "")

  property bool popupOpen: false
  property int activeTab: 0
  property bool hasSnapshot: false
  property bool probeMissing: false

  // Live telemetry state (also overridable via `omarchy agent look plugin --set`)
  property var snapshot: ({})
  property real cpuPct: 0
  property real gpuPct: 0
  property real ramPct: 0
  property real powerW: 0
  property real tempC: 0
  property real netRxBps: 0
  property real netTxBps: 0
  property int fanRpm: 0
  property real batteryPct: 0

  // Rolling sparkline histories (40 points)
  property var cpuHistory: []
  property var gpuHistory: []
  property var ramHistory: []
  property var diskReadHistory: []
  property var diskWriteHistory: []
  property var netRxHistory: []
  property var netTxHistory: []
  property var powerHistory: []

  readonly property var tabs: [
    { id: 0, cli: "cpu", icon: "\u{F0EE0}", key: "tab.cpu" },
    { id: 1, cli: "gpu", icon: "\u{F08AE}", key: "tab.gpu" },
    { id: 2, cli: "ram", icon: "\u{F061A}", key: "tab.ram" },
    { id: 3, cli: "disk", icon: "\u{F02CA}", key: "tab.disk" },
    { id: 4, cli: "net", icon: "\u{F05A9}", key: "tab.net" },
    { id: 5, cli: "battery", icon: "\u{F0079}", key: "tab.battery" },
    { id: 6, cli: "sensors", icon: "\u{F050F}", key: "tab.sensors" },
    { id: 7, cli: "bluetooth", icon: "\u{F00AF}", key: "tab.bt" },
    { id: 8, cli: "clock", icon: "\u{F0954}", key: "tab.clock" }
  ]

  function close() { popupOpen = false }

  function openTab(tabIndex) {
    if (popupOpen && activeTab === tabIndex) {
      popupOpen = false
    } else {
      activeTab = tabIndex
      popupOpen = true
    }
  }

  function applyFanPreset(preset) {
    var allowed = { "auto": true, "25": true, "50": true, "80": true, "max": true }
    if (!allowed[preset]) return
    Quickshell.execDetached([
      "sh",
      "-c",
      'p=$(command -v stats-probe || echo "$HOME/.local/bin/stats-probe"); msg=$("$p" --fan "$1" 2>&1) || omarchy-notification-send "Stats Fan Control" "$msg"',
      "_",
      preset
    ])
  }

  function launchDashboard(tabCli) {
    popupOpen = false
    var target = tabCli || "overview"
    Quickshell.execDetached([
      "sh",
      "-c",
      'if command -v omarchy-stats >/dev/null; then exec omarchy-stats --tab "$1"; else exec "$HOME/.local/bin/omarchy-stats" --tab "$1"; fi',
      "_",
      target
    ])
  }

  function resolveProbeCommand() {
    var ms = String(root.intervalMs)
    if (root.configuredProbePath.length > 0) {
      return [root.configuredProbePath, "--stream", "--interval-ms", ms]
    }
    var pluginDir = decodeURIComponent(Qt.resolvedUrl(".").toString().replace(/^file:\/\//, ""))
    var script = 'for p in "$(command -v stats-probe 2>/dev/null)" "$HOME/.local/bin/stats-probe" "$1/target/release/stats-probe"; do ' +
                 'if [ -n "$p" ] && [ -x "$p" ]; then exec "$p" --stream --interval-ms "$2"; fi; done; exit 127'
    return ["sh", "-c", script, "_", pluginDir, ms]
  }

  function ingestLine(line) {
    var trimmed = String(line || "").trim()
    if (trimmed.length === 0 || trimmed.charAt(0) !== "{") return
    try {
      var data = JSON.parse(trimmed)
      root.snapshot = data
      root.hasSnapshot = true
      root.probeMissing = false

      var c = Number(data.cpu ? data.cpu.total_pct : 0) || 0
      var g = Number(data.gpu ? data.gpu.usage_pct : 0) || 0
      var r = Number(data.ram ? data.ram.used_pct : 0) || 0
      var pw = Number(data.sensors && data.sensors.total_power_w !== null && data.sensors.total_power_w !== undefined
                      ? data.sensors.total_power_w : (data.battery ? Math.abs(data.battery.power_w || 0) : 0)) || 0
      var tp = Number(data.sensors && data.sensors.hottest_temp_c !== null && data.sensors.hottest_temp_c !== undefined
                      ? data.sensors.hottest_temp_c : 0) || 0
      var rx = Number(data.network ? data.network.rx_bytes_per_sec : 0) || 0
      var tx = Number(data.network ? data.network.tx_bytes_per_sec : 0) || 0
      var dr = Number(data.disk ? data.disk.read_bytes_per_sec : 0) || 0
      var dw = Number(data.disk ? data.disk.write_bytes_per_sec : 0) || 0

      root.cpuPct = c
      root.gpuPct = g
      root.ramPct = r
      root.powerW = pw
      root.tempC = tp
      root.netRxBps = rx
      root.netTxBps = tx
      root.fanRpm = Number(data.sensors && data.sensors.max_fan_rpm ? data.sensors.max_fan_rpm : 0) || 0
      root.batteryPct = Number(data.battery ? data.battery.capacity_pct : 0) || 0

      root.cpuHistory = Fmt.pushHistory(root.cpuHistory, c, 40)
      root.gpuHistory = Fmt.pushHistory(root.gpuHistory, g, 40)
      root.ramHistory = Fmt.pushHistory(root.ramHistory, r, 40)
      root.diskReadHistory = Fmt.pushHistory(root.diskReadHistory, dr, 40)
      root.diskWriteHistory = Fmt.pushHistory(root.diskWriteHistory, dw, 40)
      root.netRxHistory = Fmt.pushHistory(root.netRxHistory, rx, 40)
      root.netTxHistory = Fmt.pushHistory(root.netTxHistory, tx, 40)
      root.powerHistory = Fmt.pushHistory(root.powerHistory, pw, 40)
    } catch (e) {
      // Ignore partial or malformed lines
    }
  }

  Translations {
    id: strings
    directory: Qt.resolvedUrl("i18n")
  }

  // Single long-lived streaming Rust process — zero per-tick subprocess fork overhead!
  Process {
    id: probeProc
    command: root.resolveProbeCommand()
    running: true
    stdout: SplitParser {
      onRead: function(line) { root.ingestLine(line) }
    }
    onExited: function(code) {
      if (code === 127) {
        root.probeMissing = true
      } else {
        restartTimer.start()
      }
    }
  }

  Timer {
    id: restartTimer
    interval: 5000
    repeat: false
    onTriggered: {
      if (!probeProc.running && !root.probeMissing) {
        probeProc.command = root.resolveProbeCommand()
        probeProc.running = true
      }
    }
  }

  // Compact modular bar indicators (horizontal or vertical bar aware)
  GridLayout {
    id: barRow
    flow: root.vertical ? GridLayout.TopToBottom : GridLayout.LeftToRight
    columnSpacing: Style.space(2)
    rowSpacing: Style.space(2)

    WidgetButton {
      visible: root.showCpu || (!root.showGpu && !root.showRam && !root.showPower && !root.showTemp && !root.showNet && !root.showFan && !root.showBattery)
      bar: root.bar
      active: root.cpuPct >= 85
      text: "\u{F0EE0} " + Math.round(root.cpuPct) + "%"
      tooltipText: strings.t("tab.cpu") + ": " + Math.round(root.cpuPct) + "%"
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(0)
      }
    }

    WidgetButton {
      visible: root.showGpu
      bar: root.bar
      active: root.gpuPct >= 85
      text: "\u{F08AE} " + Math.round(root.gpuPct) + "%"
      tooltipText: strings.t("tab.gpu") + ": " + Math.round(root.gpuPct) + "%"
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(1)
      }
    }

    WidgetButton {
      visible: root.showRam
      bar: root.bar
      active: root.ramPct >= 85
      text: "\u{F061A} " + Math.round(root.ramPct) + "%"
      tooltipText: strings.t("tab.ram") + ": " + Math.round(root.ramPct) + "%"
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(2)
      }
    }

    WidgetButton {
      visible: root.showPower
      bar: root.bar
      text: "\u{F140B} " + root.powerW.toFixed(1) + "W"
      tooltipText: strings.t("sensors.powers") + ": " + root.powerW.toFixed(1) + " W"
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(6)
      }
    }

    WidgetButton {
      visible: root.showTemp
      bar: root.bar
      active: root.tempC >= 80
      text: "\u{F050F} " + Math.round(root.tempC) + "°"
      tooltipText: strings.t("sensors.temps") + ": " + root.tempC.toFixed(1) + " °C"
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(6)
      }
    }

    WidgetButton {
      visible: root.showNet
      bar: root.bar
      text: "↓" + Fmt.formatCompactSpeed(root.netRxBps) + " ↑" + Fmt.formatCompactSpeed(root.netTxBps)
      tooltipText: strings.t("tab.net")
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(4)
      }
    }

    WidgetButton {
      visible: root.showFan && root.fanRpm > 0
      bar: root.bar
      text: "\u{F0210} " + root.fanRpm
      tooltipText: strings.t("sensors.fans") + ": " + root.fanRpm + " RPM"
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(6)
      }
    }

    WidgetButton {
      visible: root.showBattery
      bar: root.bar
      active: root.batteryPct > 0 && root.batteryPct <= 15
      text: "\u{F0079} " + Math.round(root.batteryPct) + "%"
      tooltipText: strings.t("tab.battery") + ": " + Math.round(root.batteryPct) + "%"
      onPressed: function(btn) {
        if (btn === Qt.MiddleButton) root.launchDashboard()
        else root.openTab(5)
      }
    }
  }

  PopupCard {
    id: popup
    anchorItem: root
    bar: root.bar
    owner: root
    open: root.popupOpen
    contentWidth: popup.fittedContentWidth(Style.space(390))
    contentHeight: popup.fittedContentHeight(popupCol.implicitHeight, Style.space(620))

    ColumnLayout {
      id: popupCol
      width: parent.width
      spacing: Style.space(8)

      // Header: Apple Silicon model + chip + Dashboard button
      RowLayout {
        Layout.fillWidth: true
        spacing: Style.space(6)

        ColumnLayout {
          Layout.fillWidth: true
          spacing: 1
          StatsUi.PlainText {
            Layout.fillWidth: true
            text: root.snapshot.system ? String(root.snapshot.system.chip || "Stats") : strings.t("title")
            font.bold: true
            font.pixelSize: Style.font.subtitle
          }
          StatsUi.PlainText {
            Layout.fillWidth: true
            text: root.snapshot.system
                  ? (String(root.snapshot.system.model || "") + " · up " + Fmt.formatUptime(root.snapshot.system.uptime_secs))
                  : strings.t("tooltip")
            color: Util.alpha(Commons.Color.popups.text, 0.6)
            font.pixelSize: Style.font.bodySmall
          }
        }

        Rectangle {
          implicitWidth: dashLabel.implicitWidth + Style.space(14)
          implicitHeight: dashLabel.implicitHeight + Style.space(8)
          radius: Math.min(6, Style.cornerRadius)
          color: dashArea.containsMouse ? Util.alpha(Commons.Color.accent, 0.25) : Util.alpha(Commons.Color.popups.text, 0.1)

          StatsUi.PlainText {
            id: dashLabel
            anchors.centerIn: parent
            text: "\u{F03CC} " + strings.t("dashboard")
            color: Commons.Color.accent
            font.bold: true
            font.pixelSize: Style.font.bodySmall
          }

          MouseArea {
            id: dashArea
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: {
              var current = root.tabs[root.activeTab]
              root.launchDashboard(current ? current.cli : "overview")
            }
          }
        }
      }

      // Module tab strip with crisp active underline
      RowLayout {
        Layout.fillWidth: true
        spacing: Style.space(2)

        Repeater {
          model: root.tabs
          delegate: Rectangle {
            required property var modelData
            readonly property bool selected: root.activeTab === modelData.id
            Layout.fillWidth: true
            implicitHeight: tabLabel.implicitHeight + Style.space(9)
            radius: Math.min(6, Style.cornerRadius)
            color: selected ? Util.alpha(Commons.Color.accent, 0.16)
                 : tabHover.containsMouse ? Util.alpha(Commons.Color.popups.text, 0.08)
                 : "transparent"

            StatsUi.PlainText {
              id: tabLabel
              anchors.centerIn: parent
              text: modelData.icon
              color: selected ? Commons.Color.accent : Util.alpha(Commons.Color.popups.text, 0.72)
              font.pixelSize: Style.font.body
            }

            Rectangle {
              visible: selected
              anchors.left: parent.left
              anchors.right: parent.right
              anchors.bottom: parent.bottom
              anchors.leftMargin: Style.space(6)
              anchors.rightMargin: Style.space(6)
              height: 2
              radius: 1
              color: Commons.Color.accent
            }

            MouseArea {
              id: tabHover
              anchors.fill: parent
              hoverEnabled: true
              cursorShape: Qt.PointingHandCursor
              onClicked: root.activeTab = modelData.id
            }
          }
        }
      }

      // Subtle hairline divider between tab strip and active module view
      Rectangle {
        Layout.fillWidth: true
        height: 1
        color: Util.alpha(Commons.Color.popups.text, 0.10)
      }

      // Error / starting state
      StatsUi.PlainText {
        visible: root.probeMissing || !root.hasSnapshot
        Layout.fillWidth: true
        wrapMode: Text.WordWrap
        color: root.probeMissing ? Commons.Color.urgent : Util.alpha(Commons.Color.popups.text, 0.65)
        text: root.probeMissing ? strings.t("status.missing") : strings.t("status.starting")
      }

      // Active module view.
      //
      // Only the selected tab is instantiated, and only while the popup is on
      // screen. This used to be a StackLayout holding all nine tabs at once,
      // which crashed the whole shell (SIGSEGV, 11 times in 3 days) when a
      // bar click changed currentIndex: the StackLayout size-hinted a hidden
      // tab's grid layout, which dereferenced a freed item
      // (QGridLayoutItem::stretchFactor -> qmlAttachedPropertiesObject). The
      // hidden tabs also rebuilt every Repeater delegate on each probe tick
      // while never being laid out, which is the likely way items went stale.
      // A tab that does not exist cannot go stale.
      //
      // The StackLayout also kept the card one constant height, that of the
      // tallest tab. Tabs are now built one at a time, so remember the tallest
      // one shown so far and never go below it: the card grows the first time
      // a taller tab is visited, then stops resizing when switching tabs.
      //
      // The Loader sits in a plain Item: that carries the height floor, while
      // the tab inside keeps its natural height, top-aligned, as it did in the
      // StackLayout (a tab given the whole floor spreads its sections apart).
      Item {
        Layout.fillWidth: true
        Layout.minimumHeight: popupCol.tabHeightFloor
        implicitHeight: tabLoader.implicitHeight

        Loader {
          id: tabLoader
          width: parent.width
          active: popup.visible && root.hasSnapshot && !root.probeMissing
          sourceComponent: popupCol.tabComponents[root.activeTab] || null

          readonly property real shownHeight: item ? item.implicitHeight : 0
          onShownHeightChanged: {
            if (shownHeight > popupCol.tabHeightFloor) popupCol.tabHeightFloor = shownHeight
          }
        }
      }

      property real tabHeightFloor: 0

      readonly property var tabComponents: [
        cpuTab, gpuTab, memoryTab, diskTab, networkTab,
        batteryTab, sensorsTab, bluetoothTab, clockTab
      ]

      Component {
        id: cpuTab
        StatsUi.CpuTab {
          cpu: root.snapshot.cpu || ({})
          history: root.cpuHistory
          strings: strings
        }
      }
      Component {
        id: gpuTab
        StatsUi.GpuTab {
          gpu: root.snapshot.gpu || ({})
          history: root.gpuHistory
          strings: strings
        }
      }
      Component {
        id: memoryTab
        StatsUi.MemoryTab {
          ram: root.snapshot.ram || ({})
          history: root.ramHistory
          strings: strings
        }
      }
      Component {
        id: diskTab
        StatsUi.DiskTab {
          disk: root.snapshot.disk || ({})
          readHistory: root.diskReadHistory
          writeHistory: root.diskWriteHistory
          strings: strings
        }
      }
      Component {
        id: networkTab
        StatsUi.NetworkTab {
          network: root.snapshot.network || ({})
          rxHistory: root.netRxHistory
          txHistory: root.netTxHistory
          strings: strings
        }
      }
      Component {
        id: batteryTab
        StatsUi.BatteryTab {
          battery: root.snapshot.battery || ({})
          powerHistory: root.powerHistory
          strings: strings
        }
      }
      Component {
        id: sensorsTab
        StatsUi.SensorsTab {
          sensors: root.snapshot.sensors || ({})
          powerHistory: root.powerHistory
          strings: strings
          onFanPresetRequested: function(preset) { root.applyFanPreset(preset) }
        }
      }
      Component {
        id: bluetoothTab
        StatsUi.BluetoothTab {
          bluetooth: root.snapshot.bluetooth || ({})
          strings: strings
        }
      }
      Component {
        id: clockTab
        StatsUi.ClockTab {
          clock: root.snapshot.clock || ({})
          strings: strings
        }
      }
    }
  }
}
