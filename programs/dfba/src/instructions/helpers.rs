use crate::{
    errors::ErrorCode,
    state::{
        AuctionResult, AuctionState, AuctionType, Order, OrderQueue, OrderType, PlaceOrderParams,
        Side,
    },
    write_bytes, ACCOUNT_AUCTION_RESULT, ACCOUNT_AUCTION_STATE, ACCOUNT_ORDER_QUEUE,
    AUCTION_RESULT_SPACE, AUCTION_STATE_SPACE, DISCRIMINATOR_LEN, ID, ORDER_LEN,
    PLACE_ORDER_PARAMS_LEN, UNINIT_BYTE,
};
use pinocchio::{
    account_info::AccountInfo,
    instruction::{Seed, Signer},
    program_error::ProgramError,
    pubkey::{find_program_address, pubkey_eq, Pubkey},
    sysvars::{rent::Rent, Sysvar},
    ProgramResult,
};
use pinocchio_system::instructions::CreateAccount;
use std::vec::Vec;

pub(crate) fn create_pda(
    payer: &AccountInfo,
    account: &AccountInfo,
    program_id: &Pubkey,
    seeds: &[&[u8]],
    space: usize,
) -> ProgramResult {
    let (expected, bump) = find_program_address(seeds, program_id);
    if !pubkey_eq(account.key(), &expected) {
        return Err(ProgramError::InvalidSeeds);
    }
    let bump_seed = [bump];
    let mut signer_seeds = Vec::with_capacity(seeds.len() + 1);
    for seed in seeds {
        signer_seeds.push(Seed::from(*seed));
    }
    signer_seeds.push(Seed::from(bump_seed.as_ref()));
    let signer = [Signer::from(signer_seeds.as_slice())];
    let lamports = Rent::get()?.minimum_balance(space);
    CreateAccount {
        from: payer,
        to: account,
        lamports,
        space: space as u64,
        owner: program_id,
    }
    .invoke_signed(&signer)
}

pub(crate) fn validate_pda(account: &AccountInfo, seeds: &[&[u8]]) -> ProgramResult {
    let (expected, _) = find_program_address(seeds, &ID);
    if !pubkey_eq(account.key(), &expected) {
        return Err(ProgramError::InvalidSeeds);
    }
    if !account.is_owned_by(&ID) {
        return Err(ProgramError::InvalidAccountOwner);
    }
    Ok(())
}

// AuctionState body layout (57 bytes after discriminator):
//   0..32  authority      [u8; 32]
//  32..40  batch_interval u64
//  40..48  last_batch_slot u64
//  48..56  batch_counter   u64
//  56      is_paused       u8
pub(crate) fn read_auction_state(account: &AccountInfo) -> Result<AuctionState, ProgramError> {
    let data = unsafe { account.borrow_data_unchecked() };
    if data.len() < DISCRIMINATOR_LEN + 57 {
        return Err(ProgramError::InvalidAccountData);
    }
    if &data[..DISCRIMINATOR_LEN] != &ACCOUNT_AUCTION_STATE {
        return Err(ProgramError::InvalidAccountData);
    }
    let ptr = unsafe { data.as_ptr().add(DISCRIMINATOR_LEN) };
    let mut authority = [0u8; 32];
    unsafe {
        core::ptr::copy_nonoverlapping(ptr, authority.as_mut_ptr(), 32);
        let batch_interval = core::ptr::read_unaligned(ptr.add(32) as *const u64);
        let last_batch_slot = core::ptr::read_unaligned(ptr.add(40) as *const u64);
        let batch_counter = core::ptr::read_unaligned(ptr.add(48) as *const u64);
        let is_paused = *ptr.add(56) != 0;
        Ok(AuctionState {
            authority,
            batch_interval,
            last_batch_slot,
            batch_counter,
            is_paused,
        })
    }
}

// AuctionState wire layout (AUCTION_STATE_SPACE = 65 bytes):
//   0.. 8  discriminator
//   8..40  authority [u8; 32]
//  40..48  batch_interval u64
//  48..56  last_batch_slot u64
//  56..64  batch_counter u64
//  64      is_paused u8
pub(crate) fn write_auction_state(account: &AccountInfo, value: &AuctionState) -> ProgramResult {
    let mut buf = [UNINIT_BYTE; AUCTION_STATE_SPACE];
    write_bytes(&mut buf[..DISCRIMINATOR_LEN], &ACCOUNT_AUCTION_STATE);
    write_bytes(&mut buf[8..40], &value.authority);
    write_bytes(&mut buf[40..48], &value.batch_interval.to_le_bytes());
    write_bytes(&mut buf[48..56], &value.last_batch_slot.to_le_bytes());
    write_bytes(&mut buf[56..64], &value.batch_counter.to_le_bytes());
    buf[64].write(value.is_paused as u8);
    let data = unsafe { account.borrow_mut_data_unchecked() };
    unsafe {
        core::ptr::copy_nonoverlapping(
            buf.as_ptr() as *const u8,
            data.as_mut_ptr(),
            AUCTION_STATE_SPACE,
        );
    }
    Ok(())
}

// OrderQueue body layout (variable):
//   0      auction_type  u8
//   1..5   order_count   u32
//   5..    orders        [Order; order_count] (ORDER_LEN bytes each)
//   end-4  max_orders    u32
pub(crate) fn read_order_queue(account: &AccountInfo) -> Result<OrderQueue, ProgramError> {
    let data = unsafe { account.borrow_data_unchecked() };
    if data.len() < DISCRIMINATOR_LEN + 9 {
        return Err(ProgramError::InvalidAccountData);
    }
    if &data[..DISCRIMINATOR_LEN] != &ACCOUNT_ORDER_QUEUE {
        return Err(ProgramError::InvalidAccountData);
    }
    let ptr = unsafe { data.as_ptr().add(DISCRIMINATOR_LEN) };
    let auction_type = match unsafe { *ptr } {
        0 => AuctionType::Bid,
        1 => AuctionType::Ask,
        _ => return Err(ProgramError::InvalidAccountData),
    };
    let order_count = unsafe { core::ptr::read_unaligned(ptr.add(1) as *const u32) } as usize;
    let required_body = 1 + 4
        + order_count
            .checked_mul(ORDER_LEN)
            .ok_or(ProgramError::InvalidAccountData)?
        + 4;
    if data.len() < DISCRIMINATOR_LEN + required_body {
        return Err(ProgramError::InvalidAccountData);
    }
    let mut orders = Vec::with_capacity(order_count);
    let mut offset = 5usize;
    for _ in 0..order_count {
        orders.push(unsafe { read_order(ptr, &mut offset)? });
    }
    let max_orders = unsafe { core::ptr::read_unaligned(ptr.add(offset) as *const u32) };
    Ok(OrderQueue {
        auction_type,
        orders,
        max_orders,
    })
}

pub(crate) fn write_order_queue(account: &AccountInfo, value: &OrderQueue) -> ProgramResult {
    let data = unsafe { account.borrow_mut_data_unchecked() };
    // Zero the tail so unused capacity bytes stay clean.
    data.fill(0);
    data[..DISCRIMINATOR_LEN].copy_from_slice(&ACCOUNT_ORDER_QUEUE);
    let body = unsafe { data.as_mut_ptr().add(DISCRIMINATOR_LEN) };
    unsafe {
        *body = match value.auction_type {
            AuctionType::Bid => 0,
            AuctionType::Ask => 1,
        };
        core::ptr::write_unaligned(body.add(1) as *mut u32, value.orders.len() as u32);
    }
    let mut offset = 5usize;
    for order in &value.orders {
        let buf = serialize_order(order);
        unsafe {
            core::ptr::copy_nonoverlapping(buf.as_ptr() as *const u8, body.add(offset), ORDER_LEN);
        }
        offset += ORDER_LEN;
    }
    unsafe {
        core::ptr::write_unaligned(body.add(offset) as *mut u32, value.max_orders);
    }
    Ok(())
}

// AuctionResult wire layout (AUCTION_RESULT_SPACE = 56 bytes):
//   0.. 8  discriminator
//   8..16  batch_id           u64
//  16..24  bid_clearing_price u64
//  24..32  bid_volume         u64
//  32..40  ask_clearing_price u64
//  40..48  ask_volume         u64
//  48..56  timestamp          i64
pub(crate) fn write_auction_result(account: &AccountInfo, value: &AuctionResult) -> ProgramResult {
    let mut buf = [UNINIT_BYTE; AUCTION_RESULT_SPACE];
    write_bytes(&mut buf[..DISCRIMINATOR_LEN], &ACCOUNT_AUCTION_RESULT);
    write_bytes(&mut buf[8..16], &value.batch_id.to_le_bytes());
    write_bytes(&mut buf[16..24], &value.bid_clearing_price.to_le_bytes());
    write_bytes(&mut buf[24..32], &value.bid_volume.to_le_bytes());
    write_bytes(&mut buf[32..40], &value.ask_clearing_price.to_le_bytes());
    write_bytes(&mut buf[40..48], &value.ask_volume.to_le_bytes());
    write_bytes(&mut buf[48..56], &value.timestamp.to_le_bytes());
    let data = unsafe { account.borrow_mut_data_unchecked() };
    unsafe {
        core::ptr::copy_nonoverlapping(
            buf.as_ptr() as *const u8,
            data.as_mut_ptr(),
            AUCTION_RESULT_SPACE,
        );
    }
    Ok(())
}

pub(crate) fn parse_u64_arg(data: &[u8]) -> Result<u64, ProgramError> {
    if data.len() != 8 {
        return Err(ProgramError::InvalidInstructionData);
    }
    Ok(unsafe { core::ptr::read_unaligned(data.as_ptr() as *const u64) })
}

// PlaceOrderParams wire layout (PLACE_ORDER_PARAMS_LEN = 18 bytes):
//   0      order_type  u8
//   1      side        u8
//   2..10  price       u64  (unaligned)
//  10..18  quantity    u64  (unaligned)
pub(crate) fn parse_place_order_params(data: &[u8]) -> Result<PlaceOrderParams, ProgramError> {
    if data.len() != PLACE_ORDER_PARAMS_LEN {
        return Err(ProgramError::InvalidInstructionData);
    }
    let ptr = data.as_ptr();
    unsafe {
        let order_type = match *ptr {
            0 => OrderType::Maker,
            1 => OrderType::Taker,
            _ => return Err(ProgramError::InvalidInstructionData),
        };
        let side = match *ptr.add(1) {
            0 => Side::Buy,
            1 => Side::Sell,
            _ => return Err(ProgramError::InvalidInstructionData),
        };
        let price = core::ptr::read_unaligned(ptr.add(2) as *const u64);
        let quantity = core::ptr::read_unaligned(ptr.add(10) as *const u64);
        Ok(PlaceOrderParams {
            order_type,
            side,
            price,
            quantity,
        })
    }
}

pub(crate) fn parse_place_order_params_vec(
    data: &[u8],
) -> Result<Vec<PlaceOrderParams>, ProgramError> {
    if data.len() < 4 {
        return Err(ProgramError::InvalidInstructionData);
    }
    let count = unsafe { core::ptr::read_unaligned(data.as_ptr() as *const u32) } as usize;
    let expected = 4usize
        .checked_add(
            count
                .checked_mul(PLACE_ORDER_PARAMS_LEN)
                .ok_or(ProgramError::InvalidInstructionData)?,
        )
        .ok_or(ProgramError::InvalidInstructionData)?;
    if data.len() != expected {
        return Err(ProgramError::InvalidInstructionData);
    }
    let mut orders = Vec::with_capacity(count);
    let base = data.as_ptr();
    let mut offset = 4usize;
    for _ in 0..count {
        unsafe {
            let ptr = base.add(offset);
            let order_type = match *ptr {
                0 => OrderType::Maker,
                1 => OrderType::Taker,
                _ => return Err(ProgramError::InvalidInstructionData),
            };
            let side = match *ptr.add(1) {
                0 => Side::Buy,
                1 => Side::Sell,
                _ => return Err(ProgramError::InvalidInstructionData),
            };
            let price = core::ptr::read_unaligned(ptr.add(2) as *const u64);
            let quantity = core::ptr::read_unaligned(ptr.add(10) as *const u64);
            orders.push(PlaceOrderParams {
                order_type,
                side,
                price,
                quantity,
            });
        }
        offset += PLACE_ORDER_PARAMS_LEN;
    }
    Ok(orders)
}

pub(crate) fn place_order(
    bid_queue: &mut OrderQueue,
    ask_queue: &mut OrderQueue,
    owner: &[u8; 32],
    params: PlaceOrderParams,
    timestamp: i64,
) -> ProgramResult {
    let queue = match (&params.order_type, &params.side) {
        (OrderType::Maker, Side::Buy) | (OrderType::Taker, Side::Sell) => bid_queue,
        (OrderType::Maker, Side::Sell) | (OrderType::Taker, Side::Buy) => ask_queue,
    };
    if queue.orders.len() >= queue.max_orders as usize {
        return Ok(());
    }
    let order_id = (timestamp as u64)
        .checked_add(queue.orders.len() as u64)
        .ok_or(ProgramError::ArithmeticOverflow)?;
    queue.orders.push(Order {
        id: order_id,
        owner: *owner,
        order_type: params.order_type,
        side: params.side,
        price: params.price,
        quantity: params.quantity,
        timestamp,
        is_active: true,
        filled_quantity: 0,
    });
    Ok(())
}

pub(crate) fn validate_order_params(params: &PlaceOrderParams) -> ProgramResult {
    if params.price == 0 || params.quantity == 0 {
        return Err(ErrorCode::InvalidOrderParameters.into());
    }
    Ok(())
}

pub(crate) fn require_not_paused(auction_state: &AuctionState) -> ProgramResult {
    if auction_state.is_paused {
        return Err(ErrorCode::AuctionPaused.into());
    }
    Ok(())
}

pub(crate) fn require_signer(account: &AccountInfo) -> ProgramResult {
    if !account.is_signer() {
        return Err(ProgramError::MissingRequiredSignature);
    }
    Ok(())
}

pub(crate) fn require_system_program(account: &AccountInfo) -> ProgramResult {
    if !pubkey_eq(account.key(), &pinocchio_system::ID) {
        return Err(ProgramError::IncorrectProgramId);
    }
    Ok(())
}

// Order wire layout (ORDER_LEN = 75 bytes):
//   0.. 8  id              u64
//   8..40  owner           [u8; 32]
//  40      order_type      u8
//  41      side            u8
//  42..50  price           u64  (unaligned)
//  50..58  quantity        u64
//  58..66  timestamp       i64
//  66      is_active       u8
//  67..75  filled_quantity u64  (unaligned)
unsafe fn read_order(ptr: *const u8, offset: &mut usize) -> Result<Order, ProgramError> {
    let base = ptr.add(*offset);
    let id = core::ptr::read_unaligned(base as *const u64);
    let mut owner = [0u8; 32];
    core::ptr::copy_nonoverlapping(base.add(8), owner.as_mut_ptr(), 32);
    let order_type = match *base.add(40) {
        0 => OrderType::Maker,
        1 => OrderType::Taker,
        _ => return Err(ProgramError::InvalidAccountData),
    };
    let side = match *base.add(41) {
        0 => Side::Buy,
        1 => Side::Sell,
        _ => return Err(ProgramError::InvalidAccountData),
    };
    let price = core::ptr::read_unaligned(base.add(42) as *const u64);
    let quantity = core::ptr::read_unaligned(base.add(50) as *const u64);
    let timestamp = core::ptr::read_unaligned(base.add(58) as *const i64);
    let is_active = *base.add(66) != 0;
    let filled_quantity = core::ptr::read_unaligned(base.add(67) as *const u64);
    *offset += ORDER_LEN;
    Ok(Order {
        id,
        owner,
        order_type,
        side,
        price,
        quantity,
        timestamp,
        is_active,
        filled_quantity,
    })
}

fn serialize_order(order: &Order) -> [core::mem::MaybeUninit<u8>; ORDER_LEN] {
    let mut buf = [UNINIT_BYTE; ORDER_LEN];
    write_bytes(&mut buf[0..8], &order.id.to_le_bytes());
    write_bytes(&mut buf[8..40], &order.owner);
    buf[40].write(match order.order_type {
        OrderType::Maker => 0,
        OrderType::Taker => 1,
    });
    buf[41].write(match order.side {
        Side::Buy => 0,
        Side::Sell => 1,
    });
    write_bytes(&mut buf[42..50], &order.price.to_le_bytes());
    write_bytes(&mut buf[50..58], &order.quantity.to_le_bytes());
    write_bytes(&mut buf[58..66], &order.timestamp.to_le_bytes());
    buf[66].write(order.is_active as u8);
    write_bytes(&mut buf[67..75], &order.filled_quantity.to_le_bytes());
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le64(val: u64, buf: &mut [u8], at: usize) {
        buf[at..at + 8].copy_from_slice(&val.to_le_bytes());
    }

    fn le32(val: u32, buf: &mut [u8], at: usize) {
        buf[at..at + 4].copy_from_slice(&val.to_le_bytes());
    }

    #[test]
    fn test_parse_u64_arg_round_trip() {
        let val: u64 = 42_000_000;
        let bytes = val.to_le_bytes();
        assert_eq!(parse_u64_arg(&bytes).unwrap(), val);
    }

    #[test]
    fn test_parse_u64_arg_rejects_wrong_len() {
        assert!(parse_u64_arg(&[1, 2, 3]).is_err());
        assert!(parse_u64_arg(&[0u8; 16]).is_err());
    }

    #[test]
    fn test_parse_place_order_params_maker_buy() {
        let mut data = [0u8; PLACE_ORDER_PARAMS_LEN];
        data[0] = 0; // Maker
        data[1] = 0; // Buy
        le64(99_000_000, &mut data, 2);
        le64(100, &mut data, 10);
        let p = parse_place_order_params(&data).unwrap();
        assert!(matches!(p.order_type, OrderType::Maker));
        assert!(matches!(p.side, Side::Buy));
        assert_eq!(p.price, 99_000_000);
        assert_eq!(p.quantity, 100);
    }

    #[test]
    fn test_parse_place_order_params_taker_sell() {
        let mut data = [0u8; PLACE_ORDER_PARAMS_LEN];
        data[0] = 1; // Taker
        data[1] = 1; // Sell
        le64(50_000_000, &mut data, 2);
        le64(25, &mut data, 10);
        let p = parse_place_order_params(&data).unwrap();
        assert!(matches!(p.order_type, OrderType::Taker));
        assert!(matches!(p.side, Side::Sell));
        assert_eq!(p.price, 50_000_000);
        assert_eq!(p.quantity, 25);
    }

    #[test]
    fn test_parse_place_order_params_rejects_bad_enum() {
        let mut data = [0u8; PLACE_ORDER_PARAMS_LEN];
        data[0] = 9; // invalid order_type
        assert!(parse_place_order_params(&data).is_err());
    }

    #[test]
    fn test_parse_place_order_params_vec_two_orders() {
        let count: u32 = 2;
        let mut data = vec![0u8; 4 + 2 * PLACE_ORDER_PARAMS_LEN];
        le32(count, &mut data, 0);
        let o0 = 4usize;
        data[o0] = 0; // Maker
        data[o0 + 1] = 0; // Buy
        le64(100, &mut data, o0 + 2);
        le64(10, &mut data, o0 + 10);
        let o1 = 4 + PLACE_ORDER_PARAMS_LEN;
        data[o1] = 1; // Taker
        data[o1 + 1] = 1; // Sell
        le64(95, &mut data, o1 + 2);
        le64(5, &mut data, o1 + 10);

        let orders = parse_place_order_params_vec(&data).unwrap();
        assert_eq!(orders.len(), 2);
        assert!(matches!(orders[0].order_type, OrderType::Maker));
        assert_eq!(orders[0].price, 100);
        assert_eq!(orders[0].quantity, 10);
        assert!(matches!(orders[1].order_type, OrderType::Taker));
        assert_eq!(orders[1].price, 95);
        assert_eq!(orders[1].quantity, 5);
    }

    #[test]
    fn test_serialize_order_round_trip() {
        let original = Order {
            id: 42,
            owner: [7u8; 32],
            order_type: OrderType::Taker,
            side: Side::Sell,
            price: 1_000_000,
            quantity: 500,
            timestamp: -9999,
            is_active: true,
            filled_quantity: 250,
        };
        let buf = serialize_order(&original);
        let buf_bytes: &[u8] =
            unsafe { core::slice::from_raw_parts(buf.as_ptr() as *const u8, ORDER_LEN) };

        // Round-trip via read_order
        let mut offset = 0usize;
        let decoded = unsafe { read_order(buf_bytes.as_ptr(), &mut offset).unwrap() };
        assert_eq!(offset, ORDER_LEN);
        assert_eq!(decoded.id, original.id);
        assert_eq!(decoded.owner, original.owner);
        assert!(matches!(decoded.order_type, OrderType::Taker));
        assert!(matches!(decoded.side, Side::Sell));
        assert_eq!(decoded.price, original.price);
        assert_eq!(decoded.quantity, original.quantity);
        assert_eq!(decoded.timestamp, original.timestamp);
        assert_eq!(decoded.is_active, original.is_active);
        assert_eq!(decoded.filled_quantity, original.filled_quantity);
    }

    #[test]
    fn test_place_order_routes_to_correct_queue() {
        let mut bid = OrderQueue {
            auction_type: AuctionType::Bid,
            orders: Vec::new(),
            max_orders: 10,
        };
        let mut ask = OrderQueue {
            auction_type: AuctionType::Ask,
            orders: Vec::new(),
            max_orders: 10,
        };
        let owner = [1u8; 32];

        place_order(
            &mut bid,
            &mut ask,
            &owner,
            PlaceOrderParams {
                order_type: OrderType::Maker,
                side: Side::Buy,
                price: 100,
                quantity: 10,
            },
            1000,
        )
        .unwrap();
        assert_eq!(bid.orders.len(), 1, "maker buy goes to bid queue");
        assert_eq!(ask.orders.len(), 0);

        place_order(
            &mut bid,
            &mut ask,
            &owner,
            PlaceOrderParams {
                order_type: OrderType::Maker,
                side: Side::Sell,
                price: 110,
                quantity: 5,
            },
            1001,
        )
        .unwrap();
        assert_eq!(bid.orders.len(), 1);
        assert_eq!(ask.orders.len(), 1, "maker sell goes to ask queue");
    }

    #[test]
    fn test_place_order_respects_max() {
        let mut bid = OrderQueue {
            auction_type: AuctionType::Bid,
            orders: Vec::new(),
            max_orders: 1,
        };
        let mut ask = OrderQueue {
            auction_type: AuctionType::Ask,
            orders: Vec::new(),
            max_orders: 10,
        };
        let owner = [2u8; 32];
        let params = || PlaceOrderParams {
            order_type: OrderType::Maker,
            side: Side::Buy,
            price: 100,
            quantity: 1,
        };
        place_order(&mut bid, &mut ask, &owner, params(), 0).unwrap();
        place_order(&mut bid, &mut ask, &owner, params(), 1).unwrap();
        assert_eq!(bid.orders.len(), 1, "queue must not exceed max_orders");
    }
}
