// UNIFORMS
struct Uniforms {
    grid_size: vec2<u32>,
    tile_offset: vec2<i32>,
};

// UNIFORM BINDING
@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

// COMPUTE SHADER BINDINGS
@group(0) @binding(1) var input_texture: texture_storage_2d<r32uint, read>;
@group(0) @binding(2) var output_texture: texture_storage_2d<r32uint, write>;

// CONSTS
const tile_size: vec2<u32> = vec2<u32>(2u, 2u);
const num_cells: u32 = tile_size.x * tile_size.y;

const default_color: u32 = 0u;
const empty_color: u32 = 0u;
const sand_color: u32 = 0xffa8dffa;

// STRUCTS
struct State {
    number: u32,
    color: u32,
}

// STATES
const EMPTY: State = State(0, empty_color);
const SAND: State = State(1, sand_color);
const VOID: State = State(3, default_color);
const UNKNOWN: State = State(4, default_color);

struct Cell {
    state: State,
    position: vec2<u32>, // position in the block
}

struct Block {
    cells: array<Cell, num_cells>,
}

struct Tile {
    block: Block,
    position: vec2<i32>,
}

fn get_state_from_color(color: u32) -> State {
    switch color {
        case EMPTY.color: {
            return EMPTY;
        }
        case SAND.color: {
            return SAND;
        }
        default: {
            return UNKNOWN;
        }
    }
}
fn get_state_from_texture_at(position: vec2<i32>) -> State {
    if (position.x < 0 || position.y < 0 || position.x >= i32(uniforms.grid_size.x) || position.y >= i32(uniforms.grid_size.y)) {
        return UNKNOWN;
    } else {
        let color = textureLoad(input_texture, position).r;
        return get_state_from_color(color);
    }
}

fn build_tile(position: vec2<i32>) -> Tile {
    let cell_1 = Cell(get_state_from_texture_at(position + vec2<i32>(0, 0)), vec2<u32>(0, 0));
    let cell_2 = Cell(get_state_from_texture_at(position + vec2<i32>(1, 0)), vec2<u32>(1, 0));
    let cell_3 = Cell(get_state_from_texture_at(position + vec2<i32>(0, 1)), vec2<u32>(0, 1));
    let cell_4 = Cell(get_state_from_texture_at(position + vec2<i32>(1, 1)), vec2<u32>(1, 1));

    let block = Block(array<Cell, num_cells>(cell_1, cell_2, cell_3, cell_4));
    let tile = Tile(block, position);


    return tile;
}

fn update_block(block: Block) -> Block {
    let top_left = block.cells[0].state;
    let top_right = block.cells[1].state;
    let bot_left = block.cells[2].state;
    let bot_right = block.cells[3].state;

    var updated: Block = block;

    if (top_left.number == SAND.number) {
        if (bot_left.number == EMPTY.number) {
            updated.cells[0].state = EMPTY;
            updated.cells[2].state = SAND;
        }
        else if (bot_right.number == EMPTY.number) {
            updated.cells[0].state = EMPTY;
            updated.cells[3].state = SAND;
        }
    }
    if (top_right.number == SAND.number) {
        if (bot_right.number == EMPTY.number) {
            updated.cells[1].state = EMPTY;
            updated.cells[3].state = SAND;
        }
        else if (bot_left.number == EMPTY.number) {
            updated.cells[1].state = EMPTY;
            updated.cells[2].state = SAND;
        }
    }

    return updated;
}

fn update_tile(tile: Tile) -> Tile {
    let updated_block = update_block(tile.block);
    let updated_tile = Tile(updated_block, tile.position);
    return updated_tile;
}

fn position_from_global_id(global_id: vec3<u32>, tile_offset: vec2<i32>) -> vec2<i32> {
    let x: i32 = i32(global_id.x) * i32(tile_size.x) + tile_offset.x;
    let y: i32 = i32(global_id.y) * i32(tile_size.y) + tile_offset.y;
    return vec2<i32>(x, y);
}

fn apply_tile(tile: Tile) {
    let coords = tile.position;
    let block = tile.block;

    for (var i: u32 = 0; i < 4; i++) {
        let block_cell = block.cells[i];
        let cell_texture_pos = coords + vec2<i32>(i32(block_cell.position.x), i32(block_cell.position.y));
        if (cell_texture_pos.x >= 0 && cell_texture_pos.x < i32(uniforms.grid_size.x) &&
                cell_texture_pos.y >= 0 && cell_texture_pos.y < i32(uniforms.grid_size.y)) {
            textureStore(output_texture, cell_texture_pos, vec4<u32>(block_cell.state.color, 0, 0, 0));
        }
    }
}



// SHADER MAIN ENTRY POINT
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let coords = position_from_global_id(global_id, uniforms.tile_offset);
    let tile = build_tile(coords);
    let updated_tile = update_tile(tile);
    apply_tile(updated_tile);
}
