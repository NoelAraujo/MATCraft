// SPDX-License-Identifier: AGPL-3.0-or-later
//! Retrato da grade do terminal e mensagens da visão para o motor.
//!
//! A visão (`src/terminal/view.rs`) não conhece PTY nem `alacritty_terminal`: desenha
//! o que está em [`TerminalGrid`] e devolve [`TerminalRequest`]. O desktop monta o
//! retrato direto da memória; a web o receberá pelo socket.

use serde::{Deserialize, Serialize};

/// Cor de uma célula, como o emulador a entrega.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalColor {
    /// Cor nomeada da paleta. Os valores seguem a ordem de `NamedColor` do emulador
    /// (`Foreground` = 256, `Background` = 257).
    Named(u16),
    /// Uma das 256 cores da paleta.
    Indexed(u8),
    Rgb { r: u8, g: u8, b: u8 },
}

impl TerminalColor {
    pub const FOREGROUND: Self = Self::Named(256);
    pub const BACKGROUND: Self = Self::Named(257);
}

impl Default for TerminalColor {
    fn default() -> Self {
        Self::FOREGROUND
    }
}

/// Atributos de desenho de uma célula. É um conjunto de bits para caber no retrato.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TerminalAttributes(pub u16);

impl std::ops::BitOr for TerminalAttributes {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl TerminalAttributes {
    pub const BOLD: Self = Self(1 << 0);
    pub const DIM: Self = Self(1 << 1);
    pub const INVERSE: Self = Self(1 << 2);
    /// Qualquer um dos sublinhados do emulador (simples, duplo, pontilhado…).
    pub const UNDERLINE: Self = Self(1 << 3);
    pub const STRIKEOUT: Self = Self(1 << 4);
    pub const HIDDEN: Self = Self(1 << 5);
    pub const WIDE_CHAR: Self = Self(1 << 6);
    pub const WIDE_CHAR_SPACER: Self = Self(1 << 7);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

/// Célula do retrato da grade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalCell {
    pub c: char,
    /// Caracteres de largura zero que acompanham `c` (acentos combinados, por exemplo).
    #[serde(default)]
    pub zerowidth: Vec<char>,
    pub fg: TerminalColor,
    pub bg: TerminalColor,
    pub attributes: TerminalAttributes,
    /// A célula está na seleção do motor (inclusive quando a seleção vem do histórico).
    #[serde(default)]
    pub selected: bool,
}

impl Default for TerminalCell {
    fn default() -> Self {
        Self {
            c: ' ',
            zerowidth: Vec::new(),
            fg: TerminalColor::FOREGROUND,
            bg: TerminalColor::BACKGROUND,
            attributes: TerminalAttributes::empty(),
            selected: false,
        }
    }
}

/// Modos do terminal que mudam o que o teclado e o mouse enviam.
/// Mesmos nomes de `alacritty_terminal::term::TermMode`, mas sem a dependência.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TerminalModes(pub u32);

impl std::ops::BitOr for TerminalModes {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl TerminalModes {
    pub const SHOW_CURSOR: Self = Self(1 << 0);
    pub const APP_CURSOR: Self = Self(1 << 1);
    pub const MOUSE_REPORT_CLICK: Self = Self(1 << 2);
    pub const BRACKETED_PASTE: Self = Self(1 << 3);
    pub const SGR_MOUSE: Self = Self(1 << 4);
    pub const MOUSE_MOTION: Self = Self(1 << 5);
    pub const ALT_SCREEN: Self = Self(1 << 6);
    pub const MOUSE_DRAG: Self = Self(1 << 7);
    pub const ALTERNATE_SCROLL: Self = Self(1 << 8);
    pub const MOUSE_MODE: Self =
        Self(Self::MOUSE_REPORT_CLICK.0 | Self::MOUSE_MOTION.0 | Self::MOUSE_DRAG.0);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

/// Forma do cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalCursorShape {
    Block,
    Underline,
    Beam,
    HollowBlock,
    Hidden,
}

/// Cursor do terminal em coordenadas da tela: a linha 0 é o topo do que está à vista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalCursor {
    /// Pode ser negativa (ou maior que `rows`) quando a tela está rolada.
    pub line: i32,
    pub column: u16,
    pub shape: TerminalCursorShape,
}

impl Default for TerminalCursor {
    fn default() -> Self {
        Self { line: 0, column: 0, shape: TerminalCursorShape::Hidden }
    }
}

/// Retrato de uma grade de terminal: só o que está à vista, em ordem de leitura.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalGrid {
    pub columns: u16,
    pub rows: u16,
    /// `rows * columns` células, da esquerda para a direita e de cima para baixo.
    pub cells: Vec<TerminalCell>,
    pub cursor: TerminalCursor,
    /// Linhas guardadas acima da tela.
    pub history_size: u32,
    /// Quantas linhas a tela está rolada para cima.
    pub display_offset: u32,
    pub modes: TerminalModes,
}

impl TerminalGrid {
    pub fn cell(&self, row: u16, column: u16) -> Option<&TerminalCell> {
        if row >= self.rows || column >= self.columns {
            return None;
        }
        let index = row as usize * self.columns as usize + column as usize;
        self.cells.get(index)
    }
}

/// Tipo de seleção, como no emulador: simples (arrasto), por palavra (duplo clique) ou por linha
/// (clique triplo).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalSelectionType {
    Simple,
    Semantic,
    Lines,
}

/// Lado da célula onde o ponteiro caiu. Escolhe se a célula da ponta entra na seleção.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalSide {
    Left,
    Right,
}

/// Pedido da visão para o motor. Entrada, seleção, redimensionamento e rolagem passam por aqui.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TerminalRequest {
    /// Teclado, colagem ou corte: leva a tela para o fim e larga a seleção.
    Input { bytes: Vec<u8> },
    /// Entrada gerada pelo próprio emulador (relatório de mouse, setas no ecrã alternativo).
    Report { bytes: Vec<u8> },
    Resize { columns: u16, rows: u16 },
    /// Rolagem em linhas; positivo sobe no histórico.
    Scroll { lines: i32 },
    /// Começa uma seleção na linha do histórico (`line` pode ser negativa).
    StartSelection { kind: TerminalSelectionType, line: i32, column: u16, side: TerminalSide },
    /// Move a ponta da seleção, mantendo a âncora onde o arrasto começou.
    ExtendSelection { line: i32, column: u16, side: TerminalSide },
    ClearSelection,
    /// Copia a seleção do motor. Sem seleção, `interrupt` envia `Ctrl+C` ao programa, como antes.
    CopySelection { interrupt: bool },
    /// Pede um retrato completo. Usado quando a diferença não se aplica ao retrato que a interface
    /// tem (depois de uma reconexão, por exemplo).
    Snapshot,
}

/// Resposta do motor a um pedido, para a web transportar pelo socket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TerminalResponse {
    /// Texto da seleção, ou `None` quando não havia nada selecionado.
    SelectionText { text: Option<String> },
}

/// Trecho contíguo de células que mudou, em ordem de leitura
/// (`index` = linha * colunas + coluna).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalCellRun {
    pub index: u32,
    pub cells: Vec<TerminalCell>,
}

/// Diferença entre dois retratos do mesmo tamanho. O que não está em `runs` continua igual;
/// um redimensionamento não cabe aqui e sai como retrato completo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalGridDiff {
    pub columns: u16,
    pub rows: u16,
    pub cursor: TerminalCursor,
    pub history_size: u32,
    pub display_offset: u32,
    pub modes: TerminalModes,
    #[serde(default)]
    pub runs: Vec<TerminalCellRun>,
}

impl TerminalGridDiff {
    /// Compara dois retratos e guarda só as células diferentes. Com tamanhos diferentes as
    /// células não têm correspondência: a diferença sai vazia e quem chama manda o retrato completo.
    pub fn between(previous: &TerminalGrid, next: &TerminalGrid) -> Self {
        let same_size = previous.columns == next.columns
            && previous.rows == next.rows
            && previous.cells.len() == next.cells.len()
            && next.cells.len() == next.columns as usize * next.rows as usize;
        let mut runs: Vec<TerminalCellRun> = Vec::new();
        if same_size {
            for (index, (before, after)) in previous.cells.iter().zip(&next.cells).enumerate() {
                if before == after {
                    continue;
                }
                match runs.last_mut() {
                    Some(run) if run.index as usize + run.cells.len() == index => run.cells.push(after.clone()),
                    _ => runs.push(TerminalCellRun { index: index as u32, cells: vec![after.clone()] }),
                }
            }
        }
        Self {
            columns: next.columns,
            rows: next.rows,
            cursor: next.cursor,
            history_size: next.history_size,
            display_offset: next.display_offset,
            modes: next.modes,
            runs,
        }
    }

    /// Quantas células a diferença carrega.
    pub fn changed_cells(&self) -> usize {
        self.runs.iter().map(|run| run.cells.len()).sum()
    }

    /// A diferença ocupa menos que o retrato inteiro? Caso contrário é melhor mandar a grade toda.
    pub fn is_smaller_than_full(&self) -> bool {
        self.changed_cells() * 2 < self.columns as usize * self.rows as usize
    }

    /// Reconstrói o retrato a partir do anterior. Devolve `false` quando o tamanho não bate
    /// (o navegador deve pedir um retrato completo).
    pub fn apply(&self, grid: &mut TerminalGrid) -> bool {
        if grid.columns != self.columns || grid.rows != self.rows || grid.cells.len() != self.columns as usize * self.rows as usize {
            return false;
        }
        grid.cursor = self.cursor;
        grid.history_size = self.history_size;
        grid.display_offset = self.display_offset;
        grid.modes = self.modes;
        for run in &self.runs {
            let start = run.index as usize;
            let end = start + run.cells.len();
            if end > grid.cells.len() {
                return false;
            }
            grid.cells[start..end].clone_from_slice(&run.cells);
        }
        true
    }
}

/// Pedido da interface web ao servidor sobre um console. O servidor escolhe a pasta e o arquivo
/// de conexão: o navegador nunca informa caminho nem comando.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ConsoleRequest {
    /// Abre o console ligado ao kernel; se já existe um para ele, o servidor devolve o mesmo.
    Open { kernel: String },
    /// Abre o shell do sistema. Recusado quando o servidor não foi iniciado com a opção.
    Shell,
    /// Entrada, relatório, redimensionamento, rolagem, seleção e cópia de um console aberto.
    Terminal { console: u64, request: TerminalRequest },
    /// Fecha o console e apaga o processo e os arquivos de conexão.
    Close { console: u64 },
}

/// Evento do console enviado pelo servidor. O primeiro retrato é completo e os seguintes são
/// diferenças quando só parte da grade mudou.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ConsoleEvent {
    /// Console pronto. `kernel` diz a que kernel ele pertence (`None` é o shell) e permite à
    /// interface ligar a resposta ao pedido que a pediu, mesmo com mais de um console a abrir.
    Opened {
        console: u64,
        #[serde(default)]
        kernel: Option<String>,
    },
    Grid { console: u64, grid: TerminalGrid },
    Diff { console: u64, diff: TerminalGridDiff },
    /// Resposta à cópia da seleção, que é do motor e não do retrato.
    Selection { console: u64, text: Option<String> },
    Closed { console: u64, reason: String },
    Error { console: u64, message: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(c: char) -> TerminalCell {
        TerminalCell {
            c,
            zerowidth: vec!['\u{301}'],
            fg: TerminalColor::Indexed(2),
            bg: TerminalColor::Rgb { r: 1, g: 2, b: 3 },
            attributes: TerminalAttributes::BOLD,
            selected: true,
        }
    }

    fn grid() -> TerminalGrid {
        TerminalGrid {
            columns: 2,
            rows: 1,
            cells: vec![cell('a'), TerminalCell::default()],
            cursor: TerminalCursor { line: 0, column: 1, shape: TerminalCursorShape::Beam },
            history_size: 40,
            display_offset: 3,
            modes: TerminalModes::APP_CURSOR,
        }
    }

    #[test]
    fn o_retrato_da_grade_atravessa_o_json() {
        let original = grid();
        let json = serde_json::to_string(&original).unwrap();
        let back: TerminalGrid = serde_json::from_str(&json).unwrap();
        assert_eq!(back, original);
        assert_eq!(back.cell(0, 0).unwrap().c, 'a');
        assert!(back.cell(0, 2).is_none());
    }

    #[test]
    fn os_pedidos_da_visao_atravessam_o_json() {
        for request in [
            TerminalRequest::Input { bytes: b">> 1+1\r".to_vec() },
            TerminalRequest::Report { bytes: b"\x1b[<64;1;1M".to_vec() },
            TerminalRequest::Resize { columns: 80, rows: 24 },
            TerminalRequest::Scroll { lines: -5 },
            TerminalRequest::StartSelection { kind: TerminalSelectionType::Semantic, line: -3, column: 7, side: TerminalSide::Left },
            TerminalRequest::ExtendSelection { line: 2, column: 0, side: TerminalSide::Right },
            TerminalRequest::ClearSelection,
            TerminalRequest::CopySelection { interrupt: false },
            TerminalRequest::Snapshot,
        ] {
            let json = serde_json::to_string(&request).unwrap();
            let back: TerminalRequest = serde_json::from_str(&json).unwrap();
            assert_eq!(back, request);
        }
    }

    #[test]
    fn a_resposta_com_o_texto_da_selecao_atravessa_o_json() {
        for response in [
            TerminalResponse::SelectionText { text: Some("linha copiada\noutra".into()) },
            TerminalResponse::SelectionText { text: None },
        ] {
            let json = serde_json::to_string(&response).unwrap();
            let back: TerminalResponse = serde_json::from_str(&json).unwrap();
            assert_eq!(back, response);
        }
    }

    #[test]
    fn os_modos_e_atributos_sao_conjuntos_de_bits() {
        let modes = TerminalModes::APP_CURSOR | TerminalModes::SGR_MOUSE | TerminalModes::MOUSE_REPORT_CLICK;
        assert!(modes.contains(TerminalModes::APP_CURSOR));
        assert!(modes.intersects(TerminalModes::MOUSE_MODE));
        assert!(modes.contains(TerminalModes::SGR_MOUSE));
        assert!(!modes.contains(TerminalModes::BRACKETED_PASTE));

        let attributes = TerminalAttributes::BOLD | TerminalAttributes::UNDERLINE;
        assert!(attributes.contains(TerminalAttributes::BOLD));
        assert!(attributes.intersects(TerminalAttributes::UNDERLINE | TerminalAttributes::DIM));
        assert!(!attributes.contains(TerminalAttributes::HIDDEN));
    }

    fn letters(columns: u16, rows: u16) -> TerminalGrid {
        let mut cells = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let c = (b'a' + ((row as usize * columns as usize + column as usize) % 26) as u8) as char;
                cells.push(TerminalCell { c, ..TerminalCell::default() });
            }
        }
        TerminalGrid { columns, rows, cells, ..TerminalGrid::default() }
    }

    fn write(grid: &mut TerminalGrid, row: u16, column: u16, c: char) {
        let index = row as usize * grid.columns as usize + column as usize;
        grid.cells[index].c = c;
    }

    #[test]
    fn a_diferenca_leva_so_as_celulas_que_mudaram_e_reconstroi_o_retrato() {
        let before = letters(6, 3);
        let mut after = before.clone();
        write(&mut after, 0, 1, 'X');
        write(&mut after, 0, 2, 'Y');
        write(&mut after, 2, 4, 'Z');
        after.cursor = TerminalCursor { line: 1, column: 2, shape: TerminalCursorShape::Beam };
        after.display_offset = 4;

        let diff = TerminalGridDiff::between(&before, &after);
        assert_eq!(diff.changed_cells(), 3);
        assert_eq!(diff.runs.len(), 2, "duas células vizinhas viram um trecho só: {:?}", diff.runs);
        assert_eq!(diff.runs[0].index, 1);
        assert_eq!(diff.runs[0].cells.len(), 2);
        assert_eq!(diff.runs[1].index, 16);
        assert!(diff.is_smaller_than_full());

        let mut rebuilt = before.clone();
        assert!(diff.apply(&mut rebuilt));
        assert_eq!(rebuilt, after);
        assert_eq!(rebuilt.cursor, after.cursor);
        assert_eq!(rebuilt.display_offset, 4);
    }

    #[test]
    fn a_diferenca_nao_representa_redimensionamento_nem_outro_tamanho() {
        let before = letters(4, 2);
        let mut after = letters(5, 2);
        write(&mut after, 1, 3, 'Z');
        let diff = TerminalGridDiff::between(&before, &after);
        assert!(diff.runs.is_empty(), "tamanho diferente não se compara célula a célula");
        let mut rebuilt = before.clone();
        assert!(!diff.apply(&mut rebuilt), "a diferença não pode ser aplicada a outro tamanho");
        assert_eq!(rebuilt, before);
    }

    #[test]
    fn a_diferenca_e_os_pedidos_do_console_atravessam_o_json() {
        let before = letters(4, 2);
        let mut after = before.clone();
        write(&mut after, 1, 0, 'K');
        let diff = TerminalGridDiff::between(&before, &after);
        let json = serde_json::to_string(&diff).unwrap();
        let back: TerminalGridDiff = serde_json::from_str(&json).unwrap();
        assert_eq!(back, diff);
        let mut rebuilt = before.clone();
        assert!(back.apply(&mut rebuilt));
        assert_eq!(rebuilt, after);

        for request in [
            ConsoleRequest::Open { kernel: "python3".into() },
            ConsoleRequest::Shell,
            ConsoleRequest::Terminal { console: 7, request: TerminalRequest::Input { bytes: b"6 * 7\r".to_vec() } },
            ConsoleRequest::Close { console: 7 },
        ] {
            let json = serde_json::to_string(&request).unwrap();
            assert_eq!(serde_json::from_str::<ConsoleRequest>(&json).unwrap(), request);
        }
        for event in [
            ConsoleEvent::Opened { console: 7, kernel: Some("python3".into()) },
            ConsoleEvent::Opened { console: 8, kernel: None },
            ConsoleEvent::Grid { console: 7, grid: letters(3, 1) },
            ConsoleEvent::Diff { console: 7, diff },
            ConsoleEvent::Selection { console: 7, text: Some("42".into()) },
            ConsoleEvent::Closed { console: 7, reason: "fechado".into() },
            ConsoleEvent::Error { console: 0, message: "sem kernel".into() },
        ] {
            let json = serde_json::to_string(&event).unwrap();
            assert_eq!(serde_json::from_str::<ConsoleEvent>(&json).unwrap(), event);
        }
    }
}
