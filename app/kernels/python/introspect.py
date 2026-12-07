# SPDX-License-Identifier: AGPL-3.0-or-later
# Introspecção do Workspace (ADR-005) para Python. Esquema: kernels/schema.json.
# O host envia ESTE arquivo inteiro num execute_request normal com store_history=false e lê a linha marcada.
# Não deixa nomes no espaço de trabalho do usuário (tudo dentro de uma função apagada ao final).
def __sci_ide_workspace():
    import json, sys, types, reprlib
    try:
        ns = get_ipython().user_ns  # noqa: F821  (existe no ipykernel)
    except Exception:
        ns = globals()
    np, pd = sys.modules.get('numpy'), sys.modules.get('pandas')  # não importa nada que o usuário não importou
    internal = {'In', 'Out', 'exit', 'quit', 'get_ipython'}
    skip_types = (types.ModuleType, types.FunctionType, types.BuiltinFunctionType, types.MethodType, type)
    scalar_types = (bool, int, float, complex, str, bytes, type(None))
    short = reprlib.Repr()
    short.maxstring = short.maxother = 60
    short.maxlist = short.maxtuple = short.maxset = short.maxdict = 6

    def is_num(x):
        return isinstance(x, (bool, int, float, complex)) or (np is not None and isinstance(x, np.number))

    def one_line(s):
        s = ' '.join(str(s).split())
        return s if len(s) <= 120 else s[:117] + '...'

    out = []
    for name, v in list(ns.items()):
        if name.startswith('_') or name in internal or isinstance(v, skip_types):
            continue
        if type(v).__module__.startswith('IPython'):
            continue
        t = type(v)
        tname = t.__name__ if t.__module__ == 'builtins' else t.__module__.split('.')[0] + '.' + t.__name__
        shape, kind, size, summary = None, 'other', 0, ''
        try:
            if pd is not None and isinstance(v, pd.DataFrame):
                kind, shape = 'table', list(v.shape)
                size = int(v.memory_usage(deep=False).sum())
            elif pd is not None and isinstance(v, pd.Series):
                kind, shape = 'vector', [len(v)]
                size = int(v.memory_usage(deep=False))
            elif np is not None and isinstance(v, np.ndarray):
                shape, size = list(v.shape), int(v.nbytes)
                kind = 'scalar' if v.ndim == 0 else 'vector' if v.ndim == 1 else 'matrix'
                if v.ndim == 0:
                    shape = None
            elif np is not None and isinstance(v, np.generic):
                kind, size = 'scalar', int(v.nbytes)
            elif isinstance(v, scalar_types):
                kind = 'scalar'
                size = sys.getsizeof(v)
                if isinstance(v, (str, bytes)) and len(v) > 1:
                    shape = [len(v)]
            elif isinstance(v, (list, tuple, range)):
                shape = [len(v)]
                size = sys.getsizeof(v)
                head = list(v[:1000]) if not isinstance(v, range) else [0]
                if all(is_num(x) for x in head):
                    kind = 'vector'
                elif head and all(isinstance(r, (list, tuple)) and len(r) == len(head[0]) and all(is_num(x) for x in r) for r in head):
                    kind, shape = 'matrix', [len(v), len(head[0])]
            elif isinstance(v, (dict, set, frozenset)):
                shape, size = [len(v)], sys.getsizeof(v)
            else:
                size = sys.getsizeof(v)
        except Exception:
            pass
        try:
            if np is not None and isinstance(v, np.ndarray):
                summary = np.array2string(v, threshold=6, edgeitems=2, max_line_width=120)
            else:
                summary = short.repr(v)
        except Exception:
            summary = '<' + tname + '>'
        out.append({'name': name, 'type': tname, 'size_bytes': size, 'summary': one_line(summary), 'shape': shape, 'kind': kind})
    out.sort(key=lambda d: d['name'])
    print('@@sci-ide:workspace@@' + json.dumps({'schema': 1, 'language': 'python', 'variables': out}))


__sci_ide_workspace()
del __sci_ide_workspace
