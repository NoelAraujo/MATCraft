# SPDX-License-Identifier: AGPL-3.0-or-later
# Fatia paginada de uma variável (matriz, vetor ou tabela) para o Variable Viewer (ADR-005). Esquema: kernels/slice-schema.json.
# O host troca @@NAME@@, @@R0@@ (linha inicial), @@RN@@ (quantas linhas), @@C0@@ e @@CN@@ (colunas) e envia o arquivo num
# execute_request normal com store_history=false. Uma linha de saída: marcador + JSON. Não deixa nomes no espaço do usuário.
def __sci_ide_slice(name, r0, rn, c0, cn):
    import json, math, sys
    try:
        ns = get_ipython().user_ns  # noqa: F821  (existe no ipykernel)
    except Exception:
        ns = globals()
    if name not in ns:
        raise NameError('variável não encontrada: ' + name)
    v = ns[name]
    np, pd = sys.modules.get('numpy'), sys.modules.get('pandas')

    def cell(x):
        if x is None:
            return None
        if np is not None and isinstance(x, np.generic):
            x = x.item()
        if isinstance(x, bool):
            return x
        if isinstance(x, int):
            return x if -2 ** 53 <= x <= 2 ** 53 else str(x)  # o JSON do navegador perde precisão acima disso
        if isinstance(x, float):
            if math.isnan(x):
                return 'NaN'
            if math.isinf(x):
                return 'Inf' if x > 0 else '-Inf'
            return x
        if pd is not None and x is getattr(pd, 'NA', object()):
            return None
        s = str(x)
        return s if len(s) <= 200 else s[:197] + '...'

    cols, labels, rows = [], None, []
    if pd is not None and isinstance(v, pd.DataFrame):
        kind, (n, m) = 'table', v.shape
        sub = v.iloc[r0:r0 + rn, c0:c0 + cn]
        cols = [{'name': str(c), 'type': str(t)} for c, t in zip(sub.columns, sub.dtypes)]
        # coluna que não é decimal/complexa: o ausente (None, NaN, NA) é "ausente", não o número NaN
        kinds = [getattr(t, 'kind', 'O') for t in sub.dtypes]
        rows = [[None if (k not in 'fc' and pd.isna(x)) else cell(x) for x, k in zip(r, kinds)]
                for r in sub.to_numpy(dtype=object).tolist()]
        if not isinstance(v.index, pd.RangeIndex):
            labels = [str(i) for i in sub.index]
    elif pd is not None and isinstance(v, pd.Series):
        kind, n, m = 'vector', len(v), 1
        if c0 == 0:
            sub = v.iloc[r0:r0 + rn]
            cols = [{'name': 'value' if v.name is None else str(v.name), 'type': str(v.dtype)}]
            numeric = getattr(v.dtype, 'kind', 'O') in 'fc'
            rows = [[cell(x) if numeric or not pd.isna(x) else None] for x in sub.tolist()]
            if not isinstance(v.index, pd.RangeIndex):
                labels = [str(i) for i in sub.index]
    elif np is not None and isinstance(v, np.ndarray):
        if v.ndim not in (1, 2):
            raise TypeError('arrays com %d dimensões ainda não têm visualizador (use fatias no console)' % v.ndim)
        a = v.reshape(-1, 1) if v.ndim == 1 else v
        kind = 'vector' if v.ndim == 1 else 'matrix'
        n, m = a.shape
        rows = [[cell(x) for x in r] for r in a[r0:r0 + rn, c0:c0 + cn].tolist()]
    elif isinstance(v, (list, tuple, range)):
        n = len(v)
        head = v[r0:r0 + rn]
        if len(head) > 0 and all(isinstance(r, (list, tuple)) for r in head):
            kind, m = 'matrix', max(len(r) for r in (v[0],) + tuple(head))
            rows = [[cell(r[j]) if j < len(r) else None for j in range(c0, min(c0 + cn, m))] for r in head]
        else:
            kind, m = 'vector', 1
            rows = [[cell(x)] for x in head] if c0 == 0 else []
    else:
        raise TypeError('tipo sem visualizador: ' + type(v).__name__)
    print('@@sci-ide:slice@@' + json.dumps({'schema': 1, 'name': name, 'kind': kind, 'shape': [n, m], 'row_offset': r0,
                                           'col_offset': c0, 'columns': cols, 'row_labels': labels, 'rows': rows}))


__sci_ide_slice('@@NAME@@', @@R0@@, @@RN@@, @@C0@@, @@CN@@)
del __sci_ide_slice
