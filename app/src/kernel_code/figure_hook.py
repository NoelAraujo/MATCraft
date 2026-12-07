# Instalado em cada kernel Python do MATCraft: mantém vivas as figuras do matplotlib exibidas pelo código do usuário
# e deixa a janela Figures editá-las. Tudo fica num módulo à parte (sys.modules['matcraft_fig']), fora do Workspace.
def _matcraft_install():
    import sys, types
    if 'matcraft_fig' in sys.modules:
        return
    from IPython import get_ipython
    ip = get_ipython()
    if ip is None:
        return
    from IPython.core.formatters import BaseFormatter
    from traitlets import ObjectName, Unicode

    mod = types.ModuleType('matcraft_fig')
    mod.figures = {}          # número -> Figure
    mod.numbers = {}          # id(Figure) -> número
    mod.next = 1
    MIME = 'application/vnd.matcraft.figure+json'

    def main_axes(fig):
        for ax in fig.axes:
            if not hasattr(ax, '_colorbar') and ax.get_label() != '<colorbar>':
                return ax
        return fig.axes[0] if fig.axes else None

    def colorbars(fig):
        return [ax for ax in fig.axes if hasattr(ax, '_colorbar')]

    def mappable(ax):
        for m in list(ax.images) + list(ax.collections):
            if getattr(m, 'get_cmap', None) is not None and getattr(m, 'get_array', lambda: None)() is not None:
                return m
        return None

    def hexcolor(c):
        from matplotlib.colors import to_hex
        try:
            return to_hex(c)
        except Exception:
            return '#1f77b4'

    def grid_on(axis):
        try:
            lines = axis.get_gridlines()
            return bool(lines) and lines[0].get_visible()
        except Exception:
            return False

    def snapshot(fig, number):
        ax = main_axes(fig)
        if ax is None:
            return {'number': number, 'axes': 0}
        d3 = hasattr(ax, 'get_zlabel')
        lines = []
        for l in ax.lines[:12]:
            lines.append({'color': hexcolor(l.get_color()), 'width': float(l.get_linewidth()),
                          'dash': l.get_linestyle(), 'marker': l.get_marker() if l.get_marker() not in (None, 'None', '') else ''})
        m = mappable(ax)
        minor = False
        try:
            minor = any(t.gridline.get_visible() for t in ax.xaxis.get_minor_ticks()[:3])
        except Exception:
            pass
        return {
            'number': number, 'axes': len(fig.axes), 'is_3d': d3,
            'title': ax.get_title(), 'xlabel': ax.get_xlabel(), 'ylabel': ax.get_ylabel(),
            'zlabel': ax.get_zlabel() if d3 else '',
            'legend': ax.get_legend() is not None, 'colorbar': bool(colorbars(fig)),
            'has_scale': m is not None,
            'xgrid': grid_on(ax.xaxis), 'ygrid': grid_on(ax.yaxis), 'zgrid': grid_on(ax.zaxis) if d3 else False,
            'minor_grid': minor, 'box': bool(ax.spines['top'].get_visible()) if not d3 else True,
            'axes_color': hexcolor(ax.get_facecolor()), 'figure_color': hexcolor(fig.get_facecolor()),
            'colormap': m.get_cmap().name if m is not None else '',
            'font_size': float(ax.xaxis.label.get_size()),
            'lines': lines,
        }

    def figure_info(fig):
        key = id(fig)
        number = mod.numbers.get(key)
        if number is None:
            number = mod.next
            mod.next += 1
            mod.numbers[key] = number
        mod.figures[number] = fig
        return snapshot(fig, number)

    class MATCraftFormatter(BaseFormatter):
        format_type = Unicode(MIME)
        print_method = ObjectName('_repr_matcraft_figure_')
        _return_type = (dict,)

        def pop(self, typ, default=None):
            # ao ser ativado, o backend inline do matplotlib remove o `Figure` de TODOS os formatadores
            # (select_figure_formats); este ignora o pedido para o registro sobreviver ao `import pyplot`
            return default

    def install_formatter():
        from matplotlib.figure import Figure
        fmt = MATCraftFormatter(parent=ip.display_formatter)
        fmt.for_type(Figure, figure_info)
        mod.formatter = fmt
        ip.display_formatter.formatters[MIME] = fmt
        # o kernel só inclui no resultado os tipos de `active_types`, uma lista fixada quando o formatador é criado
        try:
            active = list(ip.display_formatter.active_types)
            if MIME not in active:
                ip.display_formatter.active_types = active + [MIME]
        except Exception:
            pass

    def apply(number, props):
        """Aplica à figura `number` as propriedades alteradas na janela Figures e a reexibe."""
        import matplotlib.pyplot as plt
        from IPython.display import display
        fig = mod.figures.get(number)
        if fig is None:
            raise KeyError('figura %s não existe mais neste kernel' % number)
        ax = main_axes(fig)
        d3 = hasattr(ax, 'get_zlabel')
        if 'title' in props or 'subtitle' in props:
            t = props.get('title', ax.get_title())
            s = props.get('subtitle', '')
            ax.set_title(t + ('\n' + s if s else ''))
        if 'xlabel' in props:
            ax.set_xlabel(props['xlabel'])
        if 'ylabel' in props:
            ax.set_ylabel(props['ylabel'])
        if 'zlabel' in props and d3:
            ax.set_zlabel(props['zlabel'])
        if 'xgrid' in props:
            ax.xaxis.grid(bool(props['xgrid']))
        if 'ygrid' in props:
            ax.yaxis.grid(bool(props['ygrid']))
        if 'zgrid' in props and d3:
            try:
                ax.zaxis._axinfo['grid']['linewidth'] = 0.8 if props['zgrid'] else 0.0
            except Exception:
                pass
        if 'minor_grid' in props:
            if props['minor_grid']:
                ax.minorticks_on()
                ax.grid(True, which='minor', alpha=0.4)
            else:
                ax.grid(False, which='minor')
                ax.minorticks_off()
        if 'box' in props and not d3:
            for side in ('top', 'right', 'bottom', 'left'):
                ax.spines[side].set_visible(bool(props['box']) or side in ('bottom', 'left'))
        for index, spec in (props.get('lines') or {}).items():
            i = int(index)
            if i < len(ax.lines):
                l = ax.lines[i]
                if 'color' in spec:
                    l.set_color(spec['color'])
                if 'width' in spec:
                    l.set_linewidth(float(spec['width']))
                if 'dash' in spec:
                    l.set_linestyle(spec['dash'])
                if 'marker' in spec:
                    l.set_marker(spec['marker'] or 'None')
        if 'legend' in props:
            if props['legend']:
                for i, l in enumerate(ax.lines):
                    if not l.get_label() or l.get_label().startswith('_'):
                        l.set_label('data%d' % (i + 1))
                if ax.get_legend_handles_labels()[0]:
                    ax.legend()
            elif ax.get_legend() is not None:
                ax.get_legend().remove()
        if 'colorbar' in props:
            existing = colorbars(fig)
            if props['colorbar'] and not existing:
                m = mappable(ax)
                if m is not None:
                    fig.colorbar(m, ax=ax)
            elif not props['colorbar']:
                for cax in existing:
                    cax.remove()
        if 'colormap' in props:
            m = mappable(ax)
            if m is not None:
                m.set_cmap(props['colormap'])
        if 'axes_color' in props:
            ax.set_facecolor(props['axes_color'])
        if 'figure_color' in props:
            fig.set_facecolor(props['figure_color'])
        if 'font_size' in props:
            fs = float(props['font_size'])
            for label in (ax.xaxis.label, ax.yaxis.label, ax.title):
                label.set_fontsize(fs)
            ax.tick_params(labelsize=fs)
        fig.canvas.draw_idle() if hasattr(fig.canvas, 'draw_idle') else None
        display(fig)

    def drop(number):
        fig = mod.figures.pop(number, None)
        if fig is not None:
            mod.numbers.pop(id(fig), None)

    mod.figure_info = figure_info
    mod.apply = apply
    mod.drop = drop
    mod.snapshot = lambda number: snapshot(mod.figures[number], number)
    sys.modules['matcraft_fig'] = mod
    try:
        install_formatter()
    except Exception:
        import traceback
        del sys.modules['matcraft_fig']
        # o motivo fica disponível para diagnóstico: sys.modules['matcraft_fig_error'].text
        sys.modules['matcraft_fig_error'] = types.SimpleNamespace(text=traceback.format_exc())

try:
    _matcraft_install()
except Exception:
    pass
del _matcraft_install
