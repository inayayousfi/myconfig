# Stop Writing Software. Start Writing Protocols.

As writing software gets cheaper, the problem of making it fit with everything else becomes obvious. To make a program fit, you have to agree with other people on how your programs will work together, and make sure that agreement stays stable. That agreement has to be made between human beings, and AI cannot take their place.

## GNOME knows best 🙄

Here is an example for you. Layer-shell is a Wayland protocol supported by most compositors (KWin, Sway and the other wlroots-based compositors, Hyprland, niri, etc.). It lets an application keep a window above all the others, at the level of the shell, as its name suggests. GNOME considers this protocol useless, so they must be right. So on GNOME, only what is approved by GNOME can stay above the other windows. An on-screen keyboard is a good example of why that matters.

I built an on-screen keyboard called [Axidev OSK](https://github.com/axide-dev/axidev-osk). It uses layer-shell to stay above the window you are typing in. I worked to make it run on as many Linux desktops as possible, because Linux lacked an on-screen keyboard with a good experience, like the ones on Windows or macOS. When I tried to bring it to GNOME, its layer-shell integration could not work there. Because GNOME does not follow a protocol that most other compositors follow, I had to "hack" around it to make the keyboard usable. GNOME does not even have a protocol of its own for this. A protocol shared by every desktop would have solved it.

Luckily, such a protocol already exists. It has still not become an official Wayland protocol, and [the request to make it one](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/merge_requests/28) has been open since 2020. In practice, a compositor without it is hard for an application to integrate with, especially for accessibility tools, which are already one of Wayland's biggest pain points.

## To each their own keyboard

When someone needs an assistive tool to use their computer at all, being able to replace that tool is what keeps the computer usable when the tool breaks. This happened to me on macOS. Since macOS 26, Apple's Accessibility Keyboard keeps catching clicks on the area where it was shown, even after it has been hidden. I needed that keyboard to work, I could no longer work with it, and I stopped using macOS. I looked for another on-screen keyboard that met my needs, found none, and started Axidev OSK.

## Eat your own interface

A large, integrated piece of software can still leave room for others. systemd is big and opinionated, but any program can use its units, sockets, timers and D-Bus interfaces without being the implementation systemd chose. The problem starts when the official choice becomes the limit of what everyone else can do.

Standardize mechanisms. Distribute opinions. A mechanism is what programs rely on to work together, for example a protocol or a system interface. An opinion is a way of putting mechanisms together, for example how a keyboard looks or when it shows up. A default is the opinion a desktop ships ready to use, for example GNOME's own on-screen keyboard. It should not be able to do anything that another keyboard cannot do too.

This gives a simple test for a platform: its authors should be able to build their own default with the same public interface they give everyone else. If they cannot, nobody else can customize it, plug into it, or build an ecosystem around it. The [Agent Client Protocol (ACP)](https://agentclientprotocol.com) lets a code editor run any coding agent that supports it. Zed, which created it, passes the test: its editor talks to its own agent through the same interface it uses for the agents you install from the ACP registry. ACP also shows where a good protocol sits: one level above the implementations, close to what the user experiences. It describes the conversation between the editor and the agent, and not how each agent works inside.

## A protocol of one

Sometimes no protocol exists yet. An on-screen keyboard has to send key presses, and every operating system has its own way to do it. For Axidev OSK, I wrote axidev-io, a library with one stable interface that handles the internal details of each system. It had to be a library, because there was no shared protocol to follow. In practice, it does the job of the protocol that is missing. It is a shame that I had to spend time on a library that mixes the interface with its implementation. I would have liked to make it a protocol, but a protocol only becomes one when several others follow it, and I have no way to make Apple or Microsoft change their systems to follow mine.

## AI can't attend the meeting

For a long time, sharing work meant sharing one implementation. Writing and maintaining several programs that do the same thing cost too much, so everyone used the same one. With AI, writing another implementation costs much less. What it does not make cheaper is the work a protocol needs: designing an interface that will still fit uses nobody has thought of yet, writing a specification that leaves no doubt, getting several projects to agree, and keeping all of that compatible for years.

You can already see this when you work with agents. Developers spend most of their time on what other people will use: the visual interface, to take a simple case, and the APIs. Few people let a model design an API alone, while they often do not read the implementation as long as it works. So the most valuable work moves from writing one more implementation to designing a protocol good enough for a hundred of them.

## The pipe outlived the programs

I think most people misread the Unix philosophy as nothing more than writing programs that each do one thing well. What made Unix last is that it standardized how programs talk to each other, at a time when writing a program was expensive. It fixed a few conventions: a file is a stream of bytes, a program reads its standard input and writes its standard output, a pipe connects one program to the next, and an exit code says whether it worked. The programs themselves can be huge, and their coupling stays weak because they follow these conventions, so any program can work with any other. Sockets, D-Bus, JSON or protobuf do the same job today: each defines a medium and a convention that two programs can share without depending on how the other one is built.

Since then, most of the Unix programs have been rewritten many times, most recently in Rust, which Ubuntu now ships by default. A shell script written decades ago still runs on top of them, because the conventions did not change. The Rust rewrite still has bugs, but its developers know exactly what to fix because the behavior it must match is already defined, and anyone who does not want it can go back to GNU's version. The same goes for the C library, where glibc and musl follow the same standards. The implementations were replaced many times and the protocol stayed, which is why these ideas are still here.

## So, start writing protocols

So when you build something others will rely on, spend most of your time on how they will talk to it and what they expect from it. Decide what it accepts, what it gives back, how it reports a failure, and what will stay the same from one version to the next. Write that down clearly enough that someone else could build another implementation from it alone. Then build your own default on that same interface, as the test above asks. Behind it, the implementation can be written by an AI, rewritten or replaced, and the people who rely on it will not notice.
