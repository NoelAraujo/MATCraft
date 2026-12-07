# Roda no sistema (fora do Flatpak): cria um PTY de verdade, com terminal de controle, e repassa bytes e tamanho.
import os, pty, sys, select, signal, fcntl, termios, tty, time

def size(fd):
    return fcntl.ioctl(fd, termios.TIOCGWINSZ, b'\0' * 8)

def leave(*_):
    raise SystemExit

pid, master = pty.fork()
if pid == 0:
    os.execvp(sys.argv[1], sys.argv[1:])
old = termios.tcgetattr(0)
tty.setraw(0)
signal.signal(signal.SIGINT, signal.SIG_IGN)  # o Ctrl+C chega como byte e vai para o PTY de dentro
signal.signal(signal.SIGWINCH, signal.SIG_IGN)
for s in (signal.SIGHUP, signal.SIGTERM):
    signal.signal(s, leave)
last, status = None, None
try:
    while True:
        now = size(0)
        if now != last:  # SIGWINCH não atravessa o flatpak-spawn: confere o tamanho
            fcntl.ioctl(master, termios.TIOCSWINSZ, now)
            last = now
        r, _, _ = select.select([0, master], [], [], 0.2)
        if 0 in r:
            d = os.read(0, 4096)
            if not d:
                break
            while d:
                d = d[os.write(master, d):]
        if master in r:
            d = os.read(master, 4096)
            if not d:
                break
            while d:
                d = d[os.write(1, d):]
except (OSError, termios.error):
    pass  # um dos lados fechou
finally:
    try:
        termios.tcsetattr(0, termios.TCSADRAIN, old)
    except termios.error:
        pass
    os.close(master)  # o filho recebe SIGHUP
    for _ in range(20):
        done, st = os.waitpid(pid, os.WNOHANG)
        if done:
            status = st
            break
        time.sleep(0.05)
    if status is None:
        os.killpg(pid, signal.SIGKILL)
        status = os.waitpid(pid, 0)[1]
os._exit(os.waitstatus_to_exitcode(status) & 0xff)
