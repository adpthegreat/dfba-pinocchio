use std::vec::Vec;

#[cfg_attr(feature = "idl", derive(shank::ShankAccount))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuctionState {
    pub authority: [u8; 32],
    pub batch_interval: u64,
    pub last_batch_slot: u64,
    pub batch_counter: u64,
    pub is_paused: bool,
}

#[cfg_attr(feature = "idl", derive(shank::ShankAccount))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderQueue {
    pub auction_type: AuctionType,
    pub orders: Vec<Order>,
    pub max_orders: u32,
}

#[cfg_attr(feature = "idl", derive(shank::ShankType))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub id: u64,
    pub owner: [u8; 32],
    pub order_type: OrderType,
    pub side: Side,
    pub price: u64,
    pub quantity: u64,
    pub timestamp: i64,
    pub is_active: bool,
    pub filled_quantity: u64,
}

#[cfg_attr(feature = "idl", derive(shank::ShankType))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuctionType {
    Bid,
    Ask,
}

#[cfg_attr(feature = "idl", derive(shank::ShankType))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OrderType {
    Maker,
    Taker,
}

#[cfg_attr(feature = "idl", derive(shank::ShankType))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

#[cfg_attr(feature = "idl", derive(shank::ShankAccount))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuctionResult {
    pub batch_id: u64,
    pub bid_clearing_price: u64,
    pub bid_volume: u64,
    pub ask_clearing_price: u64,
    pub ask_volume: u64,
    pub timestamp: i64,
}

#[cfg_attr(feature = "idl", derive(shank::ShankType))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceOrderParams {
    pub order_type: OrderType,
    pub side: Side,
    pub price: u64,
    pub quantity: u64,
}
