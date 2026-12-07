# Lançador do `jupyter console --existing` para o MATCraft (console do painel Terminal).
# MATCRAFT_INTERRUPT_FILE: criar este arquivo pede ao app que interrompa o kernel; MATCRAFT_KERNEL_LANG: python | julia | r
import os, re, sys
try:
    from jupyter_console.app import ZMQTerminalIPythonApp
    from jupyter_console.ptshell import ZMQTerminalInteractiveShell as Shell, Token, ask_yes_no
except ImportError as e:
    print('O console do kernel precisa do pacote jupyter_console neste Python:\n  %s\n' % sys.executable)
    print('Instale com:\n  %s -m pip install --user jupyter_console\n' % sys.executable)
    print('Outro Python pode ser escolhido pela variável MATCRAFT_CONSOLE_PYTHON.\n(%s)' % e)
    sys.exit(1)

REQUEST = os.environ['MATCRAFT_INTERRUPT_FILE']
LANG = os.environ.get('MATCRAFT_KERNEL_LANG', 'python').lower()
NAMES = {'r': 'quit|q'}.get(LANG, 'exit|quit')
EXIT = re.compile(r'^\s*(%s)\s*(\([^()]*\))?\s*;?\s*$' % NAMES)

_run_cell, _include = Shell.run_cell, Shell.include_output
_complete, _iopub = Shell.handle_is_complete_reply, Shell.handle_iopub

# aparência do Command Window do MATLAB: só `>>`, sem numeração, sem `Out[n]:` e sem banner
PROMPT = '>> '
# o traceback do Python e o do Julia citam a célula pelo número que o prompt já não mostra
CELL = re.compile(r'((?:Cell|@)(?:\s|\x1b\[[\d;]*m)+)In\[\d+\]')

def get_prompt_tokens(self, ec=None):
    return [(Token.Text, PROMPT)]

def get_continuation_tokens(self, width):
    return [(Token.Text, ' ' * width)]

def get_out_prompt_tokens(self):
    return [(Token.Text, '')]

def show_banner(self, *args, **kwargs):
    pass

def unnumber(msg):
    if msg['msg_type'] == 'error':
        msg['content']['traceback'] = [CELL.sub(r'\1input', frame) for frame in msg['content']['traceback']]

# como o original, mas a linha em branco antes do prompt só vem depois de uma saída
async def interact(self, loop=None, display_banner=None):
    while self.keep_running:
        if self.__dict__.pop('matcraft_printed', False):
            print()
        try:
            code = await self.prompt_for_code()
        except EOFError:
            if not self.confirm_exit or ask_yes_no('Do you really want to exit ([y]/n)?', 'y', 'n'):
                self.ask_exit()
        else:
            if code:
                self.run_cell(code, store_history=True)

# kernel ocupado: o console desistia da consulta de "comando completo" para sempre, e o Enter parava de enviar
def handle_is_complete_reply(self, msg_id, timeout=None):
    try:
        return _complete(self, msg_id, timeout=max(timeout or 0, 10))
    finally:
        self.use_kernel_is_complete = True

# (2) sair do console nunca encerra o kernel
def run_cell(self, cell, store_history=True):
    if (cell or '').strip() in ('clc', 'clc;'):
        sys.stdout.write('\033[H\033[2J\033[3J')  # tela e rolagem
        sys.stdout.flush()
        return
    if EXIT.match(cell or ''):
        return self.ask_exit()
    return _run_cell(self, cell, store_history)

def ask_exit(self):
    self.keepkernel = True
    self.keep_running = False

# (6) de fora, mostra só o que o usuário executou no app; as consultas internas ficam escondidas.
# O texto é montado aqui, sem o `Remote` e o `Out[n]:` do console, e escrito por flush_external.
def include_output(self, msg):
    unnumber(msg)
    if self.from_here(msg):
        if msg['msg_type'] in ('stream', 'execute_result', 'display_data', 'error'):
            self.matcraft_printed = True
        return _include(self, msg)
    if self.include_other_output and msg['parent_header'].get('msg_id', '').startswith('matcraft-run-'):
        text = external_text(self, msg['msg_type'], msg['content'])
        if text:
            self.__dict__.setdefault('matcraft_out', []).append(text)
    return False

def external_text(self, kind, content):
    if kind == 'stream':
        return content['text']
    if kind == 'error':
        return '\n'.join(content['traceback']) + '\n'
    if kind in ('execute_result', 'display_data'):
        data = content['data']
        if (kind == 'execute_result' or not self.handle_rich_data(data)) and 'text/plain' in data:
            return data['text/plain'].rstrip('\n') + '\n'
    return ''

# com o prompt na tela, a saída precisa entrar acima dele: apaga, escreve e redesenha
def flush_external(self):
    text = ''.join(self.__dict__.pop('matcraft_out', []))
    if not text:
        return

    def write():
        sys.stdout.write(text if text.endswith('\n') else text + '\n')
        sys.stdout.flush()

    app = getattr(getattr(self, 'pt_cli', None), 'app', None)
    if app is not None and app.is_running:
        from prompt_toolkit.application import run_in_terminal
        run_in_terminal(write)
    else:
        write()

def handle_iopub(self, msg_id=''):
    try:
        return _iopub(self, msg_id)
    finally:
        flush_external(self)

def handle_image(self, data, mime):
    # MATCraft recebe a mesma imagem pelo IOPub e a abre em Figures.
    # Indica que a imagem foi tratada sem chamar o visualizador do terminal.
    return True


Shell.run_cell, Shell.ask_exit, Shell.include_output = run_cell, ask_exit, include_output
Shell.handle_is_complete_reply = handle_is_complete_reply
Shell.handle_iopub = handle_iopub
Shell.get_prompt_tokens, Shell.get_continuation_tokens = get_prompt_tokens, get_continuation_tokens
Shell.get_out_prompt_tokens, Shell.show_banner, Shell.interact = get_out_prompt_tokens, show_banner, interact
Shell.handle_image = handle_image

class App(ZMQTerminalIPythonApp):
    # (1) Ctrl+C: interrompe o kernel, que não foi iniciado pelo console
    def handle_sigint(self, *args):
        if self.shell._executing:
            open(REQUEST, 'w').close()
        else:
            raise KeyboardInterrupt

if __name__ == '__main__':
    App.launch_instance()
