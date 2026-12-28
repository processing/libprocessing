use processing::prelude::*;

fn main() -> error::Result<()> {
    init(Config::default())?;
    let lights = dmx_artnet("127.0.0.1", 0)?;
    dmx_write(lights, 1, &[255, 64, 0])?;
    dmx_send(lights)?;
    dmx_destroy(lights)?;
    exit(0)
}
