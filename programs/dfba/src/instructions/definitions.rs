use crate::state::PlaceOrderParams;
use shank::ShankInstruction;

#[derive(ShankInstruction)]
pub enum DfbaInstruction {
    /// Initialize the auction program: create auction state and bid/ask order queues.
    #[account(0, writable, name = "auction_state", desc = "Auction state PDA")]
    #[account(1, writable, name = "bid_queue", desc = "Bid order queue PDA")]
    #[account(2, writable, name = "ask_queue", desc = "Ask order queue PDA")]
    #[account(3, signer, name = "authority", desc = "Authority and fee payer")]
    #[account(4, name = "system_program", desc = "System program")]
    Initialize { batch_interval: u64 },

    /// Place a single order into the appropriate queue.
    #[account(0, signer, name = "order_placer", desc = "Order placer")]
    #[account(1, name = "auction_state", desc = "Auction state")]
    #[account(2, writable, name = "bid_queue", desc = "Bid order queue")]
    #[account(3, writable, name = "ask_queue", desc = "Ask order queue")]
    #[account(4, name = "system_program", desc = "System program")]
    PlaceOrder(PlaceOrderParams),

    /// Place multiple orders in a single transaction.
    #[account(0, signer, name = "order_placer", desc = "Order placer")]
    #[account(1, name = "auction_state", desc = "Auction state")]
    #[account(2, writable, name = "bid_queue", desc = "Bid order queue")]
    #[account(3, writable, name = "ask_queue", desc = "Ask order queue")]
    #[account(4, name = "system_program", desc = "System program")]
    PlaceMultipleOrders { orders: Vec<PlaceOrderParams> },

    /// Cancel all orders placed by the signer.
    #[account(0, signer, name = "owner", desc = "Order owner")]
    #[account(1, writable, name = "bid_queue", desc = "Bid order queue")]
    #[account(2, writable, name = "ask_queue", desc = "Ask order queue")]
    CancelAllOrders,

    /// Cancel all existing orders and atomically post new ones.
    #[account(0, signer, name = "order_placer", desc = "Order placer")]
    #[account(1, name = "auction_state", desc = "Auction state")]
    #[account(2, writable, name = "bid_queue", desc = "Bid order queue")]
    #[account(3, writable, name = "ask_queue", desc = "Ask order queue")]
    #[account(4, name = "system_program", desc = "System program")]
    CancelAllAndPostNewOrders { orders: Vec<PlaceOrderParams> },

    /// Initialize an auction result account for a given batch.
    #[account(0, writable, name = "result", desc = "Auction result PDA")]
    #[account(1, signer, name = "payer", desc = "Fee payer")]
    #[account(2, name = "system_program", desc = "System program")]
    InitializeResult { batch_id: u64 },

    /// Execute the batch auction and write the clearing result.
    #[account(0, writable, name = "auction_state", desc = "Auction state")]
    #[account(1, writable, name = "bid_queue", desc = "Bid order queue")]
    #[account(2, writable, name = "ask_queue", desc = "Ask order queue")]
    #[account(3, writable, name = "result", desc = "Auction result PDA")]
    #[account(4, signer, name = "authority", desc = "Authority")]
    #[account(5, name = "system_program", desc = "System program")]
    ExecuteBatch { batch_id: u64 },
}
