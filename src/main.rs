use std::collections::HashMap;
use nusb::{list_devices, transfer::RequestBuffer};
use std::error::Error;
use tokio;
use std::time::{Instant, Duration};

// Morse code mapping: a-z, 0-9, space, comma, slash
fn morse_map() -> HashMap<char, &'static str> {
    [
        ('a', ".-"), ('b', "-..."), ('c', "-.-."),
        ('d', "-.."), ('e', "."), ('f', "..-."),
        ('g', "--."), ('h', "...."), ('i', ".."),
        ('j', ".---"), ('k', "-.-"), ('l', ".-.."),
        ('m', "--"), ('n', "-."), ('o', "---"),
        ('p', ".--."), ('q', "--.-"), ('r', ".-."),
        ('s', "..."), ('t', "-"), ('u', "..-"),
        ('v', "...-"), ('w', ".--"), ('x', "-..-"),
        ('y', "-.--"), ('z', "--.."),
        ('0', "-----"), ('1', ".----"), ('2', "..---"),
        ('3', "...--"), ('4', "....-"), ('5', "....."),
        ('6', "-...."), ('7', "--..."), ('8', "---.."),
        ('9', "----."), (',', "--..--"), ('/', "-..-."),
        ('?', "..--.."), ('.', ".-.-.-"), ('!', "-.-.--"),
    ].iter().copied().collect()
}

// Reverse morse map for decoding
fn reverse_morse_map() -> HashMap<String, char> {
    morse_map().iter().map(|(&c, &s)| (s.to_string(), c)).collect()
}

struct MorseDecoder {
    reverse_map: HashMap<String, char>,
    current_pattern: String,
    last_release_time: Option<Instant>,
    decoded_text: String,
    char_gap: Duration,
    word_gap: Duration,
}

impl MorseDecoder {
    fn new() -> Self {
        Self {
            reverse_map: reverse_morse_map(),
            current_pattern: String::new(),
            last_release_time: None,
            decoded_text: String::new(),
            char_gap: Duration::from_millis(300),
            word_gap: Duration::from_millis(700),
        }
    }

    fn add_dit(&mut self) {
        self.current_pattern.push('.');
        print!(".");
        std::io::Write::flush(&mut std::io::stdout()).unwrap();
    }

    fn add_dah(&mut self) {
        self.current_pattern.push('-');
        print!("-");
        std::io::Write::flush(&mut std::io::stdout()).unwrap();
    }

    fn check_for_decode(&mut self) {
        if let Some(release_time) = self.last_release_time {
            let pause = Instant::now().duration_since(release_time);
            
            if pause > self.char_gap && !self.current_pattern.is_empty() {
                self.decode_current_pattern();
            }
            
            if pause > self.word_gap && !self.decoded_text.is_empty() 
                && !self.decoded_text.ends_with(' ') {
                print!(" ");
                self.decoded_text.push(' ');
                std::io::Write::flush(&mut std::io::stdout()).unwrap();
            }
        }
    }

    fn decode_current_pattern(&mut self) {
        if self.current_pattern.is_empty() {
            return;
        }
        
        if let Some(&ch) = self.reverse_map.get(&self.current_pattern) {
            print!(" = {}", ch);
            self.decoded_text.push(ch);
        } else {
            print!(" = ?");
        }
        
        println!();
        std::io::Write::flush(&mut std::io::stdout()).unwrap();
        
        self.current_pattern.clear();
    }

    fn set_release_time(&mut self) {
        self.last_release_time = Some(Instant::now());
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    println!("VBand USB CW Paddle - Morse Decoder");
    println!("===================================");
    
    // List all devices
    println!("Available USB devices:");
    let devices: Vec<_> = list_devices()?.collect();
    for device_info in &devices {
        println!("VID={:04x}, PID={:04x}",
                 device_info.vendor_id(),
                 device_info.product_id());
    }
    
    // Find VBand device
    let device_info = devices.iter()
        .find(|dev| dev.vendor_id() == 0x413d && dev.product_id() == 0x2107)
        .ok_or("VBand device (413d:2107) not found")?;
    
    println!("\nConnecting to VBand device...");
    let device = device_info.open()?;
    
    println!("Claiming interface 0...");
    let interface = device.claim_interface(0)?;
    println!("✓ Interface claimed successfully!");
    
    println!("\n*** Morse Code Decoder ***");
    println!("DOT = Left paddle (bit 0)");
    println!("DAH = Right paddle (bit 4)");
    println!("\nTesting endpoints...");
    
    // Try different endpoints
    let endpoints = [0x81, 0x82, 0x83, 0x84];
    
    for &endpoint in &endpoints {
        print!("Trying endpoint 0x{:02x}... ", endpoint);
        std::io::Write::flush(&mut std::io::stdout()).unwrap();
        
        let buffer = RequestBuffer::new(64);
        
        match tokio::time::timeout(
            tokio::time::Duration::from_millis(500),
            interface.bulk_in(endpoint, buffer)
        ).await {
            Ok(completion) => {
                match completion.status {
                    Ok(_) if completion.data.len() > 0 => {
                        println!("✓ Working! Starting decoder...\n");
                        println!("─────────────────────────────────────────────────");
                        println!("Start sending Morse code now!\n");
                        read_and_decode(&interface, endpoint).await?;
                        return Ok(());
                    }
                    Ok(_) => {
                        println!("No data");
                    }
                    Err(e) => {
                        println!("Error: {:?}", e);
                    }
                }
            }
            Err(_) => {
                println!("Timeout");
            }
        }
    }
    
    // If no endpoint worked during testing, try continuous read on 0x81
    println!("\nNo immediate data on any endpoint.");
    println!("Starting continuous read on endpoint 0x81...");
    println!("Press a paddle now to activate!\n");
    println!("─────────────────────────────────────────────────");
    println!("Start sending Morse code now!\n");
    
    read_and_decode(&interface, 0x81).await?;
    
    Ok(())
}

async fn read_and_decode(
    interface: &nusb::Interface,
    endpoint: u8
) -> Result<(), Box<dyn Error>> {
    let mut decoder = MorseDecoder::new();
    let mut last_state = (false, false);
    
    loop {
        let buffer = RequestBuffer::new(64);
        let completion = interface.bulk_in(endpoint, buffer).await;
        
        match completion.status {
            Ok(_) if completion.data.len() > 0 => {
                let (dot, dah) = decode_paddle_state(&completion.data);
                
                let (last_dot, last_dah) = last_state;
                
                // DOT paddle pressed
                if dot && !last_dot {
                    decoder.add_dit();
                }
                
                // DAH paddle pressed
                if dah && !last_dah {
                    decoder.add_dah();
                }
                
                // Any paddle released
                if !dot && !dah && (last_dot || last_dah) {
                    decoder.set_release_time();
                }
                
                last_state = (dot, dah);
                
                // Check for decode
                if !dot && !dah {
                    decoder.check_for_decode();
                }
            }
            Ok(_) => {
                // Empty read, this is normal
            }
            Err(e) => {
                eprintln!("Read error: {:?}", e);
                tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
            }
        }
        
        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
    }
}

fn decode_paddle_state(data: &[u8]) -> (bool, bool) {
    if data.is_empty() {
        return (false, false);
    }
    
    let byte = data[0];
    let dot = byte & 0x01 != 0;
    let dah = byte & 0x10 != 0;
    
    (dot, dah)
}