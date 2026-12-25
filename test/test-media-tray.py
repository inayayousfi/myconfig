#!/usr/bin/env python3

import copy
import importlib.machinery
import importlib.util
import os
from pathlib import Path
import shlex
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import MagicMock, patch


sys.dont_write_bytecode = True
TRAY = Path(__file__).resolve().parents[1] / "dotfiles/pipewire/.local/bin/inayos-media-tray"
loader = importlib.machinery.SourceFileLoader("media_tray", str(TRAY))
spec = importlib.util.spec_from_loader(loader.name, loader)
tray = importlib.util.module_from_spec(spec)
loader.exec_module(tray)

STEREO = "front-left,front-right"


def device(index, name, channels=STEREO):
    return {
        "index": index, "name": name, "description": name.upper(), "channel_map": channels,
        "properties": {"device.api": "alsa"},
    }


class FakeAudio(tray.AudioRouting):
    """Stands in for the audio server; what real devices play stays unchecked."""

    def __init__(self, state):
        self.sinks = [device(1, "fiio"), device(2, "speaker")]
        self.streams = [
            {"index": 10, "sink": 1, "properties": {}},
            {"index": 11, "sink": 2, "properties": {}},
        ]
        self.loaded = {}
        self.default = "fiio"
        self.next_module = 100
        self.end_stream = False
        super().__init__(state)

    def listing(self, kind):
        return copy.deepcopy(self.sinks if kind == "sinks" else self.streams)

    def index(self, name):
        return next(sink["index"] for sink in self.sinks if sink["name"] == name)

    def command(self, *args):
        if args == ("get-default-sink",):
            return self.default
        if args[0] == "set-default-sink":
            self.index(args[1])
            self.default = args[1]
        elif args == ("list", "short", "modules"):
            return "\n".join(f"{index}\t{arguments}\t" for index, arguments in self.loaded.items())
        elif args[0] == "load-module":
            props = dict(arg.split("=", 1) for arg in shlex.split(" ".join(args[2:])))
            targets = props["slaves"].split(",") if "slaves" in props else [props["master"]]
            self.next_module += 1
            index = self.next_module
            for number, target in enumerate(targets):
                self.streams.append({
                    "index": index * 10 + number, "sink": self.index(target), "module": index,
                    "properties": {"node.name": "output." + props["sink_name"]},
                })
            self.loaded[str(index)] = f"{args[1]}\t{' '.join(args[2:])}"
            self.sinks.append({"index": index, "name": props["sink_name"], "channel_map": props["channel_map"], "properties": {}})
        elif args[0] == "move-sink-input":
            stream = next(item for item in self.streams if item["index"] == int(args[1]))
            if self.end_stream:
                self.streams.remove(stream)
                self.end_stream = False
                raise RuntimeError("Stream ended")
            stream["sink"] = self.index(args[2])
        elif args[0] == "unload-module":
            self.loaded.pop(args[1])
            self.sinks = [sink for sink in self.sinks if sink["index"] != int(args[1])]
            self.streams = [item for item in self.streams if item.get("module") != int(args[1])]
        else:
            raise AssertionError(args)
        return ""

    def unplug(self, name):
        self.sinks = [sink for sink in self.sinks if sink["name"] != name]
        if self.default == name:
            self.default = self.sinks[0]["name"]

    def heard_on(self, stream):
        """The devices a stream reaches, with the channel handling on the way."""
        def follow(sink, path):
            name = next(item["name"] for item in self.sinks if item["index"] == sink)
            fed = [item for item in self.streams if item["properties"].get("node.name") == "output." + name]
            if not fed:
                return {(name, path)}
            arguments = self.loaded[str(sink)]
            step = "swap" if "master_channel_map=front-right,front-left" in arguments else \
                "mono" if "channels=1" in arguments else ""
            return set().union(*(follow(item["sink"], path + step) for item in fed))
        return follow(next(item["sink"] for item in self.streams if item["index"] == stream), "")


class AudioRoutingTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.state = Path(folder.name) / "inayos/media-tray.json"
        self.audio = FakeAudio(self.state)
        self.audio.apply()

    def test_nothing_changes_before_a_choice(self):
        self.assertEqual(self.audio.default, "fiio")
        self.assertEqual(self.audio.loaded, {})
        self.assertEqual(self.audio.heard_on(11), {("speaker", "")})

    def test_each_output_plays_in_its_own_mode(self):
        self.audio.set_mode("fiio", "mono")
        self.audio.set_mode("speaker", "swap")
        self.assertEqual(self.audio.heard_on(10), {("fiio", "mono")})
        self.audio.select("speaker", True)
        self.assertEqual(self.audio.heard_on(10), {("fiio", "mono"), ("speaker", "swap")})
        self.audio.select("fiio", False)
        self.assertEqual(self.audio.heard_on(10), {("speaker", "swap")})
        self.audio.set_mode("speaker", "normal")
        self.assertEqual(self.audio.heard_on(10), {("speaker", "")})
        self.assertEqual((self.audio.default, self.audio.loaded), ("speaker", {}))

    def test_the_last_output_stays_selected(self):
        self.audio.select("fiio", False)
        self.assertEqual(self.audio.active, ["fiio"])

    def test_a_second_pass_changes_nothing(self):
        self.audio.set_mode("fiio", "mono")
        self.audio.select("speaker", True)
        before = copy.deepcopy((self.audio.loaded, self.audio.streams, self.audio.default))
        self.audio.apply()
        self.assertEqual((self.audio.loaded, self.audio.streams, self.audio.default), before)

    def test_a_new_stream_on_a_selected_device_gets_its_mode(self):
        self.audio.set_mode("fiio", "swap")
        self.audio.streams.append({"index": 12, "sink": 1, "properties": {}})
        self.audio.apply()
        self.assertEqual(self.audio.heard_on(12), {("fiio", "swap")})

    def test_a_stream_that_ends_during_the_move_is_not_a_failure(self):
        self.audio.end_stream = True
        self.audio.set_mode("fiio", "swap")
        self.assertTrue(self.audio.loaded)

    def test_an_unplugged_output_comes_back_to_its_place(self):
        self.audio.set_mode("fiio", "mono")
        self.audio.select("speaker", True)
        self.audio.unplug("fiio")
        self.audio.apply()
        self.assertEqual((self.audio.default, self.audio.loaded), ("speaker", {}))
        self.audio.sinks.append(device(3, "fiio"))
        self.audio.default = "fiio"
        self.audio.apply()
        self.audio.streams.append({"index": 12, "sink": self.audio.index(self.audio.default), "properties": {}})
        self.assertEqual(self.audio.heard_on(12), {("fiio", "mono"), ("speaker", "")})

    def test_the_choice_survives_a_restart_of_the_audio_server(self):
        self.audio.set_mode("fiio", "mono")
        self.audio.select("speaker", True)
        self.audio.sinks = self.audio.sinks[:2]
        self.audio.streams = self.audio.streams[:1]
        self.audio.streams[0]["sink"] = 1
        self.audio.loaded, self.audio.default = {}, "speaker"
        self.audio.apply()
        self.assertEqual(self.audio.heard_on(10), {("fiio", "mono"), ("speaker", "")})

    def test_the_choice_survives_a_restart_of_the_tray(self):
        self.audio.set_mode("fiio", "swap")
        self.audio.select("speaker", True)
        again = FakeAudio(self.state)
        again.apply()
        self.assertEqual(again.heard_on(10), {("fiio", "swap"), ("speaker", "")})

    def test_an_output_chosen_in_the_desktop_is_followed_in_its_mode(self):
        self.audio.set_mode("speaker", "mono")
        self.audio.default = "speaker"
        self.audio.apply()
        self.assertEqual(self.audio.active, ["speaker"])
        self.assertEqual(self.audio.heard_on(11), {("speaker", "mono")})

    def test_a_virtual_sink_of_another_program_is_left_alone(self):
        self.audio.sinks.append({"index": 9, "name": "effects", "channel_map": STEREO, "properties": {}})
        self.assertNotIn("effects", self.audio.outputs())
        self.audio.default = "effects"
        self.audio.apply()
        self.assertEqual(self.audio.default, "effects")

    def test_an_output_without_left_and_right_is_never_swapped(self):
        self.audio.sinks[1]["channel_map"] = "mono"
        self.audio.set_mode("speaker", "swap")
        self.audio.select("speaker", True)
        self.assertEqual(self.audio.heard_on(10), {("fiio", ""), ("speaker", "")})

    def test_a_damaged_choice_file_is_ignored(self):
        self.state.parent.mkdir(parents=True, exist_ok=True)
        for text in ("", "[]", '{"selected": 3, "modes": 1}'):
            self.state.write_text(text)
            audio = FakeAudio(self.state)
            audio.apply()
            self.assertEqual(audio.default, "fiio")

    def test_command_reports_failure_and_timeout(self):
        routing = tray.AudioRouting(self.state)
        with patch.object(tray.subprocess, "run", return_value=subprocess.CompletedProcess([], 1, "", "Unavailable")):
            with self.assertRaisesRegex(RuntimeError, "Unavailable"):
                routing.command("get-default-sink")
        with patch.object(tray.subprocess, "run", side_effect=subprocess.TimeoutExpired("pactl", 5)):
            with self.assertRaises(subprocess.TimeoutExpired):
                routing.command("get-default-sink")


class BestRateTests(unittest.TestCase):
    WIDE = [(44100, 384000)]
    SPEAKER = [(48000, 192000)]
    USB_MIC = [(44100, 48000)]
    FIXED_MIC = [(48000, 48000)]
    WEBCAM_MIC = [(16000, 16000)]

    def test_highest_rate_every_device_accepts(self):
        self.assertEqual(tray.best_rate(self.WIDE, [self.SPEAKER, self.USB_MIC, self.FIXED_MIC]), 48000)
        self.assertEqual(tray.best_rate(self.WIDE, [self.SPEAKER]), 192000)
        self.assertEqual(tray.best_rate(self.WIDE, []), 384000)

    def test_low_rate_microphone_does_not_lower_the_others(self):
        wide = [(8000, 384000)]
        self.assertEqual(tray.best_rate(wide, [self.SPEAKER, self.USB_MIC, self.WEBCAM_MIC]), 48000)

    def test_output_never_gets_a_rate_it_refuses(self):
        self.assertEqual(tray.best_rate(self.WEBCAM_MIC, [self.SPEAKER, self.USB_MIC]), 16000)


class TrayMenuTests(unittest.TestCase):
    def test_outputs_and_modes_are_chosen_from_the_menu(self):
        os.environ["QT_QPA_PLATFORM"] = "offscreen"
        from PySide6.QtWidgets import QApplication

        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        audio = FakeAudio(Path(folder.name) / "media-tray.json")
        icon = MagicMock()

        def use_menu():
            menu = icon.setContextMenu.call_args.args[0]
            icon.activated.connect.assert_not_called()

            def find(text):
                return next(action for action in menu.actions() if action.text() == text)

            def click(action):
                action.trigger()
                QApplication.processEvents()

            self.assertTrue(find("FIIO").isChecked())
            self.assertFalse(find("SPEAKER").isChecked())
            click(find("SPEAKER"))
            self.assertTrue(find("SPEAKER").isChecked())
            click(find("FIIO: Normal").menu().actions()[1])
            self.assertTrue(find("FIIO: Mono").menu().actions()[1].isChecked())
            self.assertEqual(audio.heard_on(10), {("fiio", "mono"), ("speaker", "")})
            click(find("SPEAKER"))
            click(find("FIIO"))
            self.assertTrue(find("FIIO").isChecked())
            self.assertTrue(find("Repair Sample Rate").isEnabled())
            return 0

        with patch.object(tray, "AudioRouting", return_value=audio), \
                patch("PySide6.QtWidgets.QSystemTrayIcon", return_value=icon), \
                patch.object(QApplication, "exec", side_effect=use_menu):
            self.assertEqual(tray.run_tray(), 0)


if __name__ == "__main__":
    unittest.main()
