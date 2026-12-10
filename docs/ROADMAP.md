# Dope Agent: first-version roadmap

## Goal

Build a general-purpose, Linux-native assistant in Rust that runs throughout the user's desktop session. Voice is its main interface: the user wakes it, speaks a request, and hears the reply. A small overlay shows status and the latest exchange and accepts typed requests when voice is inconvenient.

The first supported desktop is this project's Linux X11/Cinnamon environment. Support for other desktops comes after the first version works here.

## First-version scope

- One Rust application runs as a user service and starts at login. It can be muted and stopped by the user.
- A local wake mechanism starts a voice turn. The app records one request, transcribes it locally, sends the text to a configured local model, and speaks the reply with local speech synthesis.
- The overlay shows idle, listening, thinking, speaking, muted, and error states. It accepts text input and displays the latest request and answer.
- The assistant answers open-ended questions and supports a few explicit Linux actions: report the time, open a URL, and save a note. Actions that change state or launch something require confirmation.
- Errors in the microphone, speech tools, model, or audio output leave the app running and tell the user what failed. A voice turn can be cancelled.
- Local configuration selects the model and speech tools. The app does not store raw audio or conversation transcripts by default.

The native actions are a small starting set, not a claim that every Linux task is supported. The agent must not execute arbitrary shell commands from model output in this version.

## Build order

1. **Text core:** a usable terminal conversation loop and clear Rust data types.
2. **Model and actions:** local model replies, a small set of typed actions, confirmation, and error handling.
3. **Voice:** microphone capture, local transcription and speech, then wake and cancel behavior.
4. **Desktop:** overlay, user service, mute control, and a complete hands-on acceptance pass.

The full lesson sequence and checks are in [COURSE.md](COURSE.md). Choose specific Rust crates and local speech tools when reaching their lesson, based on the simplest working option in the environment. Keep the interfaces small enough to change a tool without rewriting the conversation loop.

## First-version acceptance

From a fresh login on the supported desktop, the agent starts without a terminal. The user can wake it, ask an open-ended question, hear an answer, and see that exchange in the overlay. The user can type a request in the overlay, ask for each supported native action, approve or decline actions that need confirmation, cancel a turn, mute the microphone, and recover from an unavailable model or speech tool without restarting the app. The README documents setup, configuration, and how to stop it.
